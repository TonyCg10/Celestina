# SHC-1 — Documents of the shell's controls

- **Opened:** 2026-12-11
- **Plan ID:** shell-controls-docs
- **Closed:** 2026-12-11
- **Successor:** none; the code units SC1 to SC6 are rows of the shell's standing plan and are named
  in [the shell controls plan](../../superpowers/plans/2026-12-11-shell-controls-plan.md). Its one
  row (SHC-1-A) is done
- **Status:** done
- **Authorization:** on 2026-12-11 the author approved the
  [preview](../../superpowers/specs/2026-12-11-shell-controls-preview/index.html) (variant V2),
  [the plan](../../superpowers/plans/2026-12-11-shell-controls-plan.md), whose unit SC0 is this one,
  and the text of [ADR 0016](../../decisions/0016-the-shell-uses-the-suite-controls.md) as the plan
  states it. Opened and closed in one commit: TRK-1, the active suite plan, holds documents of the
  shell's tracks only, and `land-unit.py` needs an open row in an active plan
- **Scope:** suite
- **Implementation checkpoint:** SHC-1
- **Author-validation checkpoint:** none

## Hypothesis

The code units of the shell's controls can start once the repository records that the shell may use
the suite's controls from `celestina-app`, through one seam, until the toolkit moves.

## Tangible outcome

- ADR 0016, accepted, with its row in the decisions index.
- The architecture standard and the root `AGENTS.md` row for `celestina-app` name the allowed surface.
- The plan and the approved preview under `docs/superpowers/`.

## Scope

- `SHC-1-A`: the ADR and its index row, the two destination rows, the copies of the plan and the
  preview, this plan, the roadmap section and the closed-plans list, and the evidence record.

## Exclusions

- Any code (units SC1 to SC6 of the plan) and the shell's ledger rows for them.

## Build order

1. `SHC-1-A`, one commit. The code units wait for it, as the plan's unit table says.

## Implementation exit

The checkpoint closes when `SHC-1-A` is `done`: the architecture, language and documentation guards
and the staged-units check pass on the sealed commit.

## Change and commit ledger

| Unit | Commit prefix | Status | Files / areas | Diffstat | Intended change | Automated evidence | Author validation |
|---|---|---|---|---|---|---|---|
| SHC-1-A | `suite:` | done | [inventory](../../inventories/2026-12-11-shell-controls-docs/SHC-1-A.numstat.tsv) | 11 files, +966/-3 | Record ADR 0016, the shell's allowed use of `celestina-app` and the shell controls plan and preview | [evidence](../../evidence/2026-12-11-shell-controls-docs.md) | None |

This plan records intent; it grants no authority.
