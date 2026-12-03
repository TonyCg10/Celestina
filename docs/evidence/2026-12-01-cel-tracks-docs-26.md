# Evidence: the greeter design and plan (CEL-TRACKS-DOCS-26)

- **Date:** 2026-12-01
- **Scope:** light unit; `CEL-TRACKS-DOCS-26` covers:
  - the new design `docs/superpowers/specs/2026-12-01-celestina-greeter-design.md`;
  - the new plan `docs/superpowers/plans/2026-12-01-celestina-greeter-plan.md`;
  - the row of this unit.
- **Environment:** worktree `suite-CEL-TRACKS-DOCS-26`, from `origin/main` `200e4a33`.
- **Artifact:** not applicable: documents only.

On 2026-11-30 the author asked for a login screen of the suite's own to replace
Noctalia's greeter. He chose variant B of the preview
(<https://claude.ai/artifact/17w1EHPgW1XM5C23LzdSfT>) and, on 2026-12-01, approved the
design with twelve fixed dots in the field, then the plan and its model table.

## Procedure

```sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
```

## Result

- **Exit:** the language guard first refused 5 lines that cited product copy or non-ASCII
  letters outside a quoted literal; reworded, it exits 0. The architecture and documentation
  guards exit 0.
- **Review:** 1 round (Opus, read only): 2 important and 9 minor findings. Fixed here: two wrong
  paths in the plan, the wording of the registration's seal, and the plan's new section "Rulings
  made at execution", which settles the two important ones (the field is cleared on every failed
  attempt; one owner for the reply deadline) and three minor ones. Deferred to `CEL-I-021`: a
  `backdrop/` directory inside a directory the greeter's user owns can be swapped for a link.
- **Differences from the approved files:** the five reworded lines above; the registration unit's
  id (`GRT-1-A` for the placeholder the author approved) with its born-archived plan; and the
  rulings section. The author approved the design and the plan before these edits.

## Limits

- Nothing was built or run: no file of a project changes.
- The preview and its source are not tracked and no guard reads them.
- The ledger row stays `active` with no inventory: the landing closes it.

## Follow-up

None.

## Landing

- **Base revision:** `6d5f9905f7176319941d8e7ad55f584ddab8c650`
- **Check:** not applicable: the suite unit changes no registered production or verification input
- **Build:** none; no registered production input changed
