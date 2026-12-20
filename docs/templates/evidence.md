# Evidence: topic

- **Date:** YYYY-MM-DD
- **Scope:** paths, unit or revision
- **Environment:** relevant toolchain/session facts
- **Artifact:** exact binary/manifest or `not applicable`
- **Session checks runs:** N (the last `run N` line of `session-checks.py` before landing), or `not applicable`

## Procedure

```sh
exact command
```

## Result

- **Exit:** code or manual outcome
- **Observed:** concise facts only
- **Class:** for a defect fix only: `one-off`, or the kind of failure and where its lesson went (`docs/standards/verification.md`, "Defects")

For component creation or refactoring, also record the canonical owner,
equivalent recipes searched, old path removed/delegated, dependency direction
and boundary tests. Do not use reduced line count as architectural proof.

## Limits

- What this does not prove.
- Checks not run and why.

## Follow-up

Link remediation, validation or `None`.
