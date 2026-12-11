# Evidence: ADR 0016, the shell's controls plan and preview (SHC-1-A)

- **Date:** 2026-12-11
- **Scope:** ordinary unit on sensitive paths (`AGENTS.md`, `docs/standards/`); `SHC-1-A`: ADR 0016
  and its index row, the destination rows in the architecture standard and the root `AGENTS.md`,
  the copies of the shell controls plan and the approved preview, the SHC-1 plan opened and closed
  here, and the root roadmap section
- **Environment:** worktree `suite-SHC-1-A` on `origin/main` at the time it was opened
- **Artifact:** not applicable; documents only

## Procedure

```sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
python3 scripts/check-staged-units.py --root . docs/inventories/2026-12-11-shell-controls-docs/SHC-1-A.numstat.tsv
```

## Result

- **Exit:** every command exits 0 on the sealed index (run before the commit).
- **Observed:** the plan keeps its text; the preview is a byte copy of the approved file.

## Limits

- Sealed by hand with `scripts/landing.py`'s helpers, as in
  [the APP-1 record](2026-12-06-app-base-docs.md): a born-archived plan has no open row for
  `land-unit.py`.
- No review round ran: documents only, and the author approved the texts on 2026-12-11.
- The preview's glass is an approximation; the plan's units carry their own nest captures.

## Follow-up

The code units of [the shell controls plan](../superpowers/plans/2026-12-11-shell-controls-plan.md),
from SC1.
