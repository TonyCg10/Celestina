# BLD-2-B: the evidence records the time and the crates of each project

- **Date:** 2026-12-18
- **Scope:** small unit on sensitive paths (`maintenance`; the landing tool and the crate selection script)
- **Environment:** worktree `suite-BLD-2-B` on `b44b57ea`
- **Artifact:** none; no production or verification input of a project changes
- **Reason:** the author asked for it on 2026-12-18. Measuring the six landings after BLD-2-A needed the
  canonical checkout's reflog, and the selections (`>> crates:`) were only on the author's terminal.
- **Model and effort:** Fable 5.2; review rounds in Result.

## What changed

| Before | Now |
|---|---|
| the `Build` line of a project ends its entries with `exit 0` and the facts told to it | it also ends with the seconds its entries took, as `, 192 s` |
| the selection of `scripts/affected-crates.py` is printed by the entry only | it is appended to the file `CELESTINA_CRATES_NOTE` names, and the `Build` line says `, crates celestina-rs: -p grafita-core` |

- The time is the entries' wall time (build and verify together), not the artifact checks around them.
- A selection repeated by one entry is written once. An entry that never asks writes none.
- `scripts/followup-verify.sh` clears the new variable with the other two.
- No verify entry changes: the script notes its own answer.

## Procedure

```sh
python3 scripts/test-land-unit.py
python3 scripts/test-affected-crates.py
sh scripts/test-followup-verify.sh
sh scripts/test-production-artifacts.sh
python3 scripts/test-preflight-budget.py
sh scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
sh scripts/check-documentation-contract.sh
python3 scripts/production_artifact.py check-inputs
```

## Result

- **Exit:** every command exit 0. `test-land-unit.py` 200 tests, `test-affected-crates.py` 7.
- **Review:** one round, Opus 5.5 subagent at its default effort, no important finding. Fixed: a note that
  cannot be encoded or decoded no longer stops the selection script or the landing; the test pins two
  selections joined. Left: the selection script's test notes only the `--workspace` answer.
- **Runs:** `test-land-unit.py` three times (first run showed the five old `Build` expectations, the third
  followed the review fixes).
- **Session checks:** not run; no Rust change. No smoke (no security path changes).

## Limits

- No real landing has written the new line yet; this unit's own landing runs the tool as it was before it.
- The time includes waiting for the shared target's lock when another build holds it.

## Landing

- **Base revision:** `b44b57ea5b2d2553b9cc6550e2ffb851a43ad23c`
- **Tier:** critical (sensitive path docs/contracts/landing.md)
- **Check:** not applicable: the suite unit changes no registered production or verification input
- **Build:** none; no registered production input changed
