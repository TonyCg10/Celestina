# Evidence: ADR 0015, destinations of Rust applications and the app-base documents (APP-1-A)

- **Date:** 2026-12-06
- **Scope:** ordinary unit on sensitive paths (`AGENTS.md`, `docs/standards/`); `APP-1-A`: ADR 0015
  and its index row, three destination rows in the architecture standard and the root
  `AGENTS.md`, the copies of the app-base design and plan, the APP-1 plan opened and closed
  here, and the root roadmap section
- **Environment:** worktree `suite-APP-1-A` on `origin/main` at the time it was opened
- **Artifact:** not applicable; documents only

## Procedure

```sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
python3 scripts/check-staged-units.py --root . docs/inventories/2026-12-06-app-base-docs/APP-1-A.numstat.tsv
```

## Result

- **Exit:** every command exits 0 on the sealed index (run before the commit).
- **Observed:** the design and the plan keep their text except the status line, the ADR link and
  the links to the study, the spike reports and the kick-off note, which stay outside the
  repository and are named in plain text.

## Limits

- Sealed by hand with `scripts/landing.py`'s `numstat_rows`, `render_inventory` and
  `sealed_diffstat`: a born-archived plan has no open row for `land-unit.py`, as in
  [the GRT-1 record](2026-12-02-greeter-registration.md).
- No review round ran: the unit is documents only and the author approved the texts on
  2026-12-06.
- Nothing here proves the design; the code units carry their own evidence.

## Follow-up

The code units of [the app-base plan](../superpowers/plans/2026-12-06-app-base-plan.md), from W1.
