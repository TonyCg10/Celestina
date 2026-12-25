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

## Follow-ups after BER-5

- `--ventana-nueva` with Berilo running starts a second CEF process on the same root; it should
  hand a new-window ask to the running one through `instance.rs` (threat model 7.3, sensitive).
- Second windows are not restored at start; the session file keeps one entry per profile.
- The pointer's shape over a page of a second window: `AppCx::set_area_cursor` reaches the main
  window's areas only.
- A window whose shown tab moved to another window shows a new blank tab, not the next tab of its
  space.
- A profile delete can race a quick switch to the same profile; refuse a switch or a new window on a
  profile whose delete is in flight.
- `activate` releases a tab in other windows before it shows it here; a failed view creation leaves
  neither window showing it.
- `AppCx` has no per-window redraw; a second window's first redraws wait for its first video frame.
