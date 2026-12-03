# GRT-1 — Register the greeter binary and the celestina-greetd crate

- **Opened:** 2026-12-02
- **Plan ID:** greeter-registration
- **Closed:** 2026-12-02
- **Successor:** none; the greeter itself is `CEL-I-020` of the shell's standing tracks. Its one
  row (GRT-1-A) is done
- **Status:** done
- **Authorization:** on 2026-12-01 the author approved
  [the greeter design](../../superpowers/specs/2026-12-01-celestina-greeter-design.md), whose §10
  names this registration and asks for his own go-ahead because it touches the rules, and
  [its plan](../../superpowers/plans/2026-12-01-celestina-greeter-plan.md) (Task 0). On
  2026-12-02, asked to land `CEL-TRACKS-DOCS-26`, `GRT-1-A` and `CEL-I-020` in that order, he
  answered "Sí, las tres". Opened and closed in one commit: TRK-1, the active suite plan, holds
  documents only, and `land-unit.py` needs an open row in an active plan
- **Scope:** suite
- **Implementation checkpoint:** GRT-1
- **Author-validation checkpoint:** none

## Hypothesis

`CEL-I-020` adds a pure crate under `celestina-rs/crates/` and a fourth binary of the shell
project. The shell's commit scope and its production contract read both from
`docs/projects.toml`, so the registry must name them before that unit lands, as `3f37f329` did
for the session lock.

## Tangible outcome

- `docs/projects.toml`, project `celestina`: `celestina-rs/crates/celestina-greetd` in
  `source_roots`, `commit_roots` and `production_inputs`, and
  `celestina/target/release/celestina-greeter` in `artifact_paths`.
- The workspace member and an empty crate skeleton in `celestina-rs/`.
- The greeter's three paths in the sensitive-path list of
  [the verification standard](../../standards/verification.md).

## Scope

- `GRT-1-A`: the registry lines, the workspace member and skeleton, the sensitive paths, this
  plan, and the suite's roadmap and status lines.

## Exclusions

- Any code of the greeter, and the production scripts: `CEL-I-020`.

## Build order

1. `GRT-1-A`, landed immediately before `CEL-I-020`: the registry names an artifact that only
   `CEL-I-020`'s build produces, so no other `celestina:` unit lands between the two.

## Implementation exit

The checkpoint closes when `GRT-1-A` is `done`: the architecture, language and documentation
guards, the registry's fixture tests and the staged-units check pass on the sealed commit.

## Change and commit ledger

| Unit | Commit prefix | Status | Files / areas | Diffstat | Intended change | Automated evidence | Author validation |
|---|---|---|---|---|---|---|---|
| GRT-1-A | `suite:` | done | [inventory](../../inventories/2026-12-02-greeter-registration/GRT-1-A.numstat.tsv) | 11 files, +175/-5 | Register the greeter binary and the celestina-greetd crate | [evidence](../../evidence/2026-12-02-greeter-registration.md) | None |

This plan records intent; it grants no authority.
