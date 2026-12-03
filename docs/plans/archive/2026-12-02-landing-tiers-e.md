# DEV-4 — Verify main in full in the background after a cheaper landing (DEV-4-E)

- **Opened:** 2026-12-03
- **Plan ID:** landing-tiers-e
- **Closed:** 2026-12-03
- **Successor:** none; DEV-4 closes with this unit
- **Status:** done
- **Authorization:** on 2026-12-02 the author asked that a landing take time
  in proportion to its change (a two-line fix took seven minutes, a weather
  change nine), approved five tiers (documents, small, medium, large,
  critical) as an improvement on what exists, chose approach A, and approved
  [the design](../../superpowers/specs/2026-12-02-landing-tiers-design.md) and
  [the plan](../../superpowers/plans/2026-12-02-landing-tiers-plan.md). Born
  archived: TRK-1, the active suite plan, excludes code, and `land-unit.py`
  needs an open row in an active plan. The archive takes only closed plans, so each
  unit of DEV-4 has a plan of its own, opened and closed in its commit
- **Scope:** suite
- **Implementation checkpoint:** DEV-4
- **Author-validation checkpoint:** none

## Hypothesis

The landing of `CEL-I-020` took 31.5 minutes: 24 of them verified again eight
apps whose artifacts four lines of `celestina-rs/Cargo.lock` could not change,
and the shell's own verification spent 262 s in the smoke and 121 s in the
tests whatever the unit touched. A tier read from the diff, with the skipped
checks run on `main` in the background, brings a small fix to about a minute
without verifying a critical change less than today.

## Tangible outcome

- `celestina-rs/Cargo.lock` and the non-inherited tables of
  `celestina-rs/Cargo.toml` no longer reach the fingerprint of an app that
  builds with its own lock (`DEV-4-A`).
- `land-unit.py` prints the tier it picked and why; the shell's verification
  runs that tier's steps and records them in `verify-scope` (`DEV-4-B`).
- Medium and large units run only the smoke phases their paths reach
  (`DEV-4-C`); a small unit skips clippy and the tests its session passed on
  the same inputs (`DEV-4-D`); a full verification of `main` follows in the
  background, and a before/after table is measured (`DEV-4-E`).

## Scope

- `DEV-4-E` — `scripts/followup-verify.sh` and its tests, the request after
  the deploy step, the `preflight` report, `--followup` and `--followup-ack`
  in `scripts/land-unit.py`, their CI wiring, the norms, the before and after
  measurements, and the suite's roadmap and status, closing DEV-4.

## Exclusions

- The release profile and incremental compilation in production builds.
- Tiers for the other apps' own verification scripts.
- The smoke in parallel with clippy and the tests; the smoke's minute waits;
  clippy of the touched crates only.

## Build order

1. `DEV-4-E`, stacked on `DEV-4-D`.

## Implementation exit

This plan closes when `DEV-4-E` is `done`: the artifact and landing tests,
the documentation guard and the staged-units check pass on the sealed commit.
It closes the DEV-4 checkpoint.

## Change and commit ledger

| Unit | Commit prefix | Status | Files / areas | Diffstat | Intended change | Automated evidence | Author validation |
|---|---|---|---|---|---|---|---|
| DEV-4-E | `suite:` | done | [inventory](../../inventories/2026-12-02-landing-tiers-e/DEV-4-E.numstat.tsv) | 13 files, +1646/-19 | Verify main in full in the background after every landing that verified less | [evidence](../../evidence/2026-12-02-landing-tiers-e.md) | None |

This plan records intent; it grants no authority.
