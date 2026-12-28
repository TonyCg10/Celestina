# ADR 0028: The shelf keeps one still picture of each minimized window

- **Date:** 2026-11-30
- **Status:** proposed
- **Amended by:** [record 0034](0034-kept-windows-live-in-the-island.md): the
  Island replaces the shelf and shows the pictures flat, in a box of the
  settings.
- **Amends:** the last sentence of decision 1 in
  [record 0027](0027-window-capture.md), "No other surface captures a window",
  for the shelf only. Record 0027's "Revisit when" named this case.

## Context

On 2026-11-29 the author asked for the minimized windows to live on a shelf at
the left edge of each output, each window shown by a still picture (CEL-D-031).
Visual organizer preview version 2 was approved that day
([preview](https://claude.ai/artifact/EhVC1JkCinuveLXNmRd8Wj)). The
[design](../../../docs/superpowers/specs/2026-11-29-celestina-window-shelf-design.md)
and the [plan](../../../docs/superpowers/plans/2026-11-29-celestina-cel-d-031-plan.md)
follow the preview. The niri fork's `U06` serves a minimized window once per
capture session, and a shelf needs its picture for as long as the window stays
minimized, so the shelf keeps its own pictures. The [evidence](../evidence/2026-11-30-cel-d-031-window-shelf.md)
records the nests and their captures.

## Decision

1. **A second capturing surface.** The shelf of minimized windows is the second
   surface that captures windows. The mini mission control and the desktop
   overview do not change. The mini mission control still shows no minimized
   window.
2. **One picture per window.** The shelf asks for a picture when a window enters
   Melibea's list, at the shell's start for windows already minimized, and after
   the shell's own lock ends. A picture is not refreshed when its window changes.
   A later reply for a window still listed replaces its picture. A window that
   leaves the list and comes back is asked again. A lock or the duty going off
   forgets every ask.
3. **Shared worker, same bounds.** The shelf uses the worker and the bounds of
   0027: one thread with its own Wayland connection, one window at a time, 400 ms
   per window, the 128 MiB limit, and hostile numbers checked before any byte is
   allocated. A mini mission control opening that arrives during a shelf turn
   waits for the whole turn: the link open for up to 1 s, the shot for up to
   400 ms, and the bake. The shelf's requests do not cancel the menu's. At most
   64 windows hold a picture; the rest stay boxes.
4. **Size.** The picture is baked on the worker to at most 170 x 115 px times the
   highest output scale, opaque over the `card` colour, and kept in memory as one
   texture. The captured frame is dropped at once.
5. **Release.** A picture is released when its window leaves the list (within
   150 ms, during the leaving fade), when `duties.bubbles` goes off, when
   Melibea's link is lost, and when the session locks. A reply that arrives after
   any of these is dropped.
6. **Privacy.** Pixels never reach a disk, a log or the bus. `Debug` prints sizes
   only. No title is logged.
7. **Failure leaves a box.** A refused, failed or late capture leaves a plain box
   with the window's icon. A window with no reply gets no picture and no message.
   It is not asked again until it leaves the list or a lock or the duty going off
   forgets its ask. The one other case: a click released the picture and the
   window is still listed 1.2 s later, so the restore did not happen; it is
   asked once more.
8. **Permission lists stay the compositor's.** The compositor's `block-out-from`
   rules and a locked session are the only permission lists. The shell adds none
   and bypasses none.

## Consequences

- The shell holds the last content of every minimized window for as long as the
  window stays minimized, which can be minutes or hours. Record 0027 held
  pictures only while a menu was open.
- A lock by another program does not release them early: the compositor covers
  the screen and refuses new captures. A lock child that ends without reporting
  the unlock leaves boxes.
- The picture is the last buffer the client committed. It may be one frame newer
  than what the person last saw. An output of a higher scale connected after the
  picture was taken shows it a little soft.
- Newly exposed in the compositor (`U06`, not this shell): any unrestricted
  Wayland client can read the last content of a minimized window. The fork
  records that.
- At most 64 windows hold a picture. A newer window beyond that stays a box.

## Revisit when

- A picture shows a window it should not, such as a blocked window or a locked
  session.
- A third surface asks for window pictures.
- Memory use with many 4K outputs turns out to matter.
