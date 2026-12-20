# Evidence: topic

- **Date:** YYYY-MM-DD
- **Scope:** light unit; unit id and paths
- **Environment:** toolchain or session facts that matter
- **Artifact:** exact binary/manifest or `not applicable`
- **Session checks runs:** N (the last `run N` line of `session-checks.py` before landing), or `not applicable`

## Procedure

```sh
exact command
```

## Result

- **Exit:** one line per command; the line count that keeps the unit light
- **Review:** rounds, findings fixed, findings deferred
- **Class:** for a defect fix only: `one-off`, or the kind of failure and where its lesson went

## Limits

- What this does not prove; checks not run and why.

## Follow-up

Deferred findings, or `None`.

Keep the record under 40 lines; the landing appends its own section after
them. No narrative and no review history.
