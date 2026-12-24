# Turmalina implementation roadmap

- **Status:** idle
- **Active implementation checkpoint:** none; delivery `TUR-1` is a row of
  the suite plan [TRK-1](../docs/plans/active/2026-11-25-cel-tracks-docs.md)
- **Related author validation:** [VALIDATION.md](VALIDATION.md)

## Hypothesis and tangible outcome

One window and one daemon cover every peripheral the author has, with
gestures and per-application buttons Solaar does not give, so Solaar and
input-remapper can be uninstalled.

The plan is
[2026-12-24-turmalina-plan.md](../docs/superpowers/plans/2026-12-24-turmalina-plan.md),
from [the design](../docs/superpowers/specs/2026-12-24-turmalina-design.md).

## Implementation exit

`scripts/complete-production.sh` succeeds, and the author passes VAL-TUR-1 to
VAL-TUR-9.

## Later

- Pairing to a Unifying receiver (Bolt only now).
- Profiles per application for the keyboard (the mouse has them).
- input-remapper's unused `hypr` preset: the thumb wheel sending
  Ctrl+PageDown / Ctrl+PageUp by direction, and a held button plus a
  sideways move sending a chord. Bindings today give the thumb wheel one
  action for both directions.
- Thumb-wheel scroll speed: the factor is untuned (one notch per 15 units).
- Writing the gamepad's light while Steam holds the node (refused now).
- Opening Cuprita on its Bluetooth page (Cuprita takes no content by
  activation yet; the button brings Cuprita forward).
- The earbuds' pinch action (the status frames do not carry it).
