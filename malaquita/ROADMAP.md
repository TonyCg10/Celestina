# Malaquita implementation roadmap

- **Status:** idle
- **Active implementation checkpoint:** none; delivery `MAL-1` is a row of
  the suite plan [TRK-1](../docs/plans/active/2026-11-25-cel-tracks-docs.md); `MAL-2`
  adds AppImage over Calisto, from its
  [plan](../docs/superpowers/plans/2026-12-26-malaquita-appimage-plan.md);
  `MAL-3` adds the leftovers of removed applications
- **Related author validation:** [VALIDATION.md](VALIDATION.md)

## Hypothesis and tangible outcome

One window installs, removes and updates software from the repositories, the
AUR and Flathub, so Shelly and the terminal update are no longer needed.

The plan is
[2026-12-25-malaquita-plan.md](../docs/superpowers/plans/2026-12-25-malaquita-plan.md),
from [the design](../docs/superpowers/specs/2026-12-24-malaquita-design.md).

## Implementation exit

`scripts/complete-production.sh` succeeds, and the author passes VAL-MAL-1 to
VAL-MAL-13 and VAL-MAL-15 to VAL-MAL-19.

## Later

- Downgrades, mirror and repository management, Flatpak remotes.
- A light theme (the suite has none yet).
