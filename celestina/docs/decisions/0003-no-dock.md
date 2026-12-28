# ADR 0003: No dock

- **Date:** 2026-10-14
- **Status:** accepted · **Amended:** 2026-11-28, 2026-11-29, 2026-12-27

## Context

The halted shell decided against a running-application dock in its
ADR 0003 (`celestina-qt/docs/decisions/0003-no-running-app-dock.md`, removed by CEL-QT-REMOVE).
The author confirmed the same choice for this shell in brainstorming. See
[the design](../../../docs/superpowers/specs/2026-10-14-celestina-rust-shell-design.md), §2.

## Decision

This shell has no dock of any kind. The launcher and the Island's Activity
page are the complete window-reach surface.

## Consequences

- No delivery opens a dock slice, parkable or fixed.
- A request for dock-like behaviour is a new discussion against the shell as
  it exists then.
- The shelf of minimized windows never gains launching, pinning, grouping or
  reordering without a new discussion (amendments of 2026-11-28 and 2026-11-29).

## Revisit when

The author raises a new discussion; nothing is scheduled to revisit it.

## Amendment (2026-11-28): the corner of minimized windows

CEL-D-019, the author's request of 2026-11-27, with the drag-to-bubble preview
version 9 approved on 2026-11-28
([design](../../../docs/superpowers/specs/2026-11-28-celestina-corner-bubbles-design.md)).
The Decision is kept as written: the shell still has no dock, that is, no
launcher, favourites or running-application list on an edge of the screen.

The corner of minimized windows is not a dock. It shows native minimized state
only, in the bottom-left corner of each output (every output shows the same
list, because the list names no output), and it replaces the bar's bubbles.
Minimized windows are reached through it and through the selector, as they
were through the bubbles and the selector.

## Amendment (2026-11-29): the shelf of minimized windows

CEL-D-031, the author's request of 2026-11-29, with version 2 of the visual
organizer preview approved that day
([design](../../../docs/superpowers/specs/2026-11-29-celestina-window-shelf-design.md)).
The shelf replaces the corner of minimized windows. It is on an edge of the
screen, the left one, and is still not a dock: it shows native minimized state
only, every output shows the same list, and a click restores a window and does
nothing else. It has no launcher, no favourites, no running-application list
and no groups; a click never puts other windows away. The Decision is kept as
written.

## Amendment (2026-12-27): the windows kept in the Island

CEL-D-049 retires the shelf: minimized windows are a numbered stack in the
Island ([record 0034](0034-kept-windows-live-in-the-island.md)). The Decision
is kept as written, and what the amendments above rule out for the shelf
(launching, pinning, grouping, reordering) stays ruled out for the stack.
