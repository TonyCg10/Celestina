# Evidence: the keymap dot design and plan (CEL-TRACKS-DOCS-20)

- **Date:** 2026-11-30
- **Scope:** `CEL-TRACKS-DOCS-20` covers:
  - the new design `docs/superpowers/specs/2026-11-30-celestina-keymap-dot-design.md`;
  - the new plan `docs/superpowers/plans/2026-11-30-celestina-cel-d-033-plan.md`;
  - the row of this unit.
- **Environment:** worktree `suite-CEL-TRACKS-DOCS-20`, from `origin/main` `796cc559`.
- **Artifact:** not applicable: documents only.

On 2026-11-30 the author asked to replace niri's light of an active binding mode with a dot
that becomes a menu of that mode's shortcuts, approved variant A of its preview and then the
plan with its model table.

## Procedure

```sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
```

## Result

- **Exit:** the language guard first refused 9 lines that quoted product copy outside a
  literal; with the copy quoted as literals in code spans it exits 0.
- **Observed:** `bash scripts/check-architecture-contract.sh` exits 0.

## Limits

- Nothing was built or run: no file of a project changes.
- The preview and its source are not tracked and no guard reads them.
- The ledger row stays `active` with no inventory: the landing closes it.

## Follow-up

None.

## Landing

- **Base revision:** `df7b4d984fe072db3dfee91bb9faf3a1075863be`
- **Check:** not applicable: the suite unit changes no registered production or verification input
- **Build:** none; no registered production input changed
