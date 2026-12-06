# APP-1 — Documents of the app base

- **Opened:** 2026-12-06
- **Plan ID:** app-base-docs
- **Closed:** 2026-12-06
- **Successor:** none; the code units of the app base (W1 onward) are rows of the shell's standing
  plan and are named in [the app-base plan](../../superpowers/plans/2026-12-06-app-base-plan.md).
  Its one row (APP-1-A) is done
- **Status:** done
- **Authorization:** on 2026-12-06 the author approved
  [the app-base design](../../superpowers/specs/2026-12-06-app-base-design.md), the text of
  [ADR 0015](../../decisions/0015-app-windows-on-the-shell-toolkit.md) and
  [the plan](../../superpowers/plans/2026-12-06-app-base-plan.md), whose Unit D is this one.
  Opened and closed in one commit: TRK-1, the active suite plan, holds documents of the shell's
  tracks only, and `land-unit.py` needs an open row in an active plan
- **Scope:** suite
- **Implementation checkpoint:** APP-1
- **Author-validation checkpoint:** none

## Hypothesis

The code units of the app base can start once the repository records that the shell's toolkit
may carry application windows, by consumer, and names where a Rust application's parts live.

## Tangible outcome

- ADR 0015, accepted, with its row in the decisions index.
- Three destination rows for Rust applications in
  [the architecture standard](../../standards/architecture.md) and in the root `AGENTS.md`.
- The design and the plan of the app base under `docs/superpowers/`.

## Scope

- `APP-1-A`: the ADR and its index row, the three destination rows, the copies of the design and
  the plan, this plan, the roadmap section and the closed-plans list, and the evidence record.

## Exclusions

- Any code of the base (units W1 to A3 of the plan) and the shell's ledger rows for them.
- The spike (unit S), which never lands, and the moves the plan lists under later units.

## Build order

1. `APP-1-A`, one commit. The code units wait for it, as the plan's unit table says.

## Implementation exit

The checkpoint closes when `APP-1-A` is `done`: the architecture, language and documentation
guards and the staged-units check pass on the sealed commit.

## Change and commit ledger

| Unit | Commit prefix | Status | Files / areas | Diffstat | Intended change | Automated evidence | Author validation |
|---|---|---|---|---|---|---|---|
| APP-1-A | `suite:` | done | [inventory](../../inventories/2026-12-06-app-base-docs/APP-1-A.numstat.tsv) | 11 files, +1258/-1 | Record ADR 0015, the destinations of Rust applications and the app-base design and plan | [evidence](../../evidence/2026-12-06-app-base-docs.md) | None |

This plan records intent; it grants no authority.
