# Evidence: TRAPS-1, the known traps in the reading order

- **Date:** 2026-12-19
- **Scope:** light unit; `TRAPS-1`, `docs/projects.toml` (two lines)
- **Environment:** worktree `suite-TRAPS-1` on `ece36921`; Fable 5.2
- **Artifact:** not applicable
- **Session checks runs:** not applicable

## Procedure

```sh
python3 scripts/agent-context.py docs/standards/traps.md
python3 scripts/agent-context.py celestina/src/app.rs
sh scripts/test-documentation-contract.sh
python3 scripts/test-preflight-budget.py
sh scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
sh scripts/check-architecture-contract.sh
python3 scripts/production_artifact.py check-inputs
```

## Result

- **Exit:** every command exit 0. Both `agent-context.py` runs print
  `docs/standards/traps.md` in the `when` tier with its trigger, and not in
  `now`.
- **Review:** one round, by the session on the two-line diff; no finding.

## Limits

- No build, lint or smoke: no project input changes.
- Whether sessions read the section their zone names is not measured.

## Follow-up

None.

## Landing

- **Base revision:** `ece36921b7bbe40a41db9e9973ee21621f62496d`
- **Tier:** critical (sensitive path docs/projects.toml)
- **Check:** not applicable: the suite unit changes no registered production or verification input
- **Build:** none; no registered production input changed
