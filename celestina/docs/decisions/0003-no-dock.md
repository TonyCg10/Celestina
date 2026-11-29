# ADR 0003: No dock

- **Date:** 2026-10-14
- **Status:** accepted · **Amended:** 2026-11-28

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
- The corner of minimized windows never gains launching, pinning, grouping or
  reordering without a new discussion (amendment of 2026-11-28).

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
