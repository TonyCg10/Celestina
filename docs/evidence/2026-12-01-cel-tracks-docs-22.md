# Evidence: the capture menu plan (CEL-TRACKS-DOCS-22)

- **Date:** 2026-12-01
- **Scope:** light unit; `CEL-TRACKS-DOCS-22` covers the new plan
  `docs/superpowers/plans/2026-12-01-celestina-cel-i-032-plan.md` and the row of this unit.
- **Environment:** worktree `suite-CEL-TRACKS-DOCS-22`, from `origin/main` `200e4a33`.
- **Artifact:** not applicable: documents only.

On 2026-11-30 the author asked for a shell menu over the capture commands of the
compositor's tools mode, chose variant A of the preview on 2026-12-01 and approved the
plan and its model table the same day. The unit is small and has no design document:
the plan carries the decisions.

## Procedure

```sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
```

## Result

- **Exit:** all three 0.
- **Review:** none of its own: the plan is read with `CEL-I-032`.

## Limits

- Nothing was built or run: no file of a project changes.
- The preview and its source are not tracked and no guard reads them.
- The ledger row stays `active` with no inventory: the landing closes it.

## Follow-up

None.

## Landing

- **Base revision:** `f254d481bd5a95cd07f94620d092d4e9d3defe07`
- **Check:** not applicable: the suite unit changes no registered production or verification input
- **Build:** none; no registered production input changed
