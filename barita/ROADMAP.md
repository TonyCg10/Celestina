# Barita implementation roadmap

- **Status:** idle
- **Active implementation checkpoint:** none; deliveries `BAR-1`, `BAR-2` and `BAR-3` are rows of
  the suite plan [TRK-1](../docs/plans/active/2026-11-25-cel-tracks-docs.md)
- **Related author validation:** [VALIDATION.md](VALIDATION.md)

## Hypothesis and tangible outcome

One window shows everything Calisto watches and lets the author change an
application's Flatpak permissions without leaving it, with undo, so
Flatseal is no longer needed for that.

The plan is
[2026-12-24-barita-plan.md](../docs/superpowers/plans/2026-12-24-barita-plan.md),
from [the design](../docs/superpowers/specs/2026-12-24-barita-design.md).

## Implementation exit

`scripts/complete-production.sh` succeeds, and the author passes VAL-BAR-1 to
VAL-BAR-13.

## Later

- The AUR approval history (`calisto aur log`) in the window.
- Editing the portal's other tables than screen sharing.
- A light theme (the suite has none yet).
