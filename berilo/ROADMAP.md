# Berilo implementation roadmap

- **Status:** idle
- **Active implementation checkpoint:** none
- **Related author validation:** none yet in [VALIDATION.md](VALIDATION.md)

## Hypothesis and tangible outcome

One browser can replace the author's current one: the sites they use render
and play, two profiles keep their sessions apart, and the vault fills logins
without the page seeing the secret.

The plan is
[2026-12-20-berilo-plan.md](../docs/superpowers/plans/2026-12-20-berilo-plan.md),
from [the design](../docs/superpowers/specs/2026-12-20-berilo-design.md) and
[the threat model](../docs/superpowers/specs/2026-12-20-berilo-threat-model.md).

## Implementation exit

`scripts/complete-production.sh` succeeds and the author's validation rows
pass.
