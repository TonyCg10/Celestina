# DLV-1-A: a ledger unit is a delivery

- **Date:** 2026-12-13
- **Scope:** light unit, documents only (`maintenance`); the root `AGENTS.md` is a sensitive path, so the landing is critical.
- **Environment:** worktree `suite-DLV-1-A` on `7b127e39`
- **Artifact:** not applicable (no production or verification input of any project changes)
- **Reason:** on 2026-12-13 the Hematita program landed five units in four hours and had seven more planned, each with its own session, checks, smoke, nest captures, review and landing. The sessions followed the rule as written: "when the unit's code is finished" ran the checks once per unit, and the plan had made every chunk a unit.
- **Change:** `docs/standards/verification.md` gains "Deliveries"; "Compile rules" in the root `AGENTS.md` says a unit is a delivery, a chunk runs `cargo check -p` and filtered tests only, and `cargo fmt` comes before the checks. The root `AGENTS.md` goes from 16382 to 16287 bytes (limit 16384).
- **Model and effort:** Fable 5.2; no review round (two paragraphs of rules, read by the author in the session).

## Procedure

```sh
bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-architecture-contract.sh
```

## Result

- **Exit:** the three guards exit 0. No code changed; `session-checks.py` not run.

## Limits

- The Hematita plan on `main` still lists thirteen units; its session amends it.
- Nothing checks the number of landings of a plan; the rule is read, not enforced.

## Landing

- **Base revision:** `069492be062dbd0d54612458a5ede1af4670384f`
- **Tier:** critical (sensitive path AGENTS.md)
- **Check:** not applicable: the suite unit changes no registered production or verification input
- **Build:** none; no registered production input changed
