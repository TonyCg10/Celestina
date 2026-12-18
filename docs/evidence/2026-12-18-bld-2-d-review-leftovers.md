# BLD-2-D: the minor findings of the BLD-2-C review

- **Date:** 2026-12-18
- **Scope:** small unit on sensitive paths (`maintenance`; the landing library, the registry reader, the agent context, a CI workflow)
- **Environment:** worktree `suite-BLD-2-D` on `49fcf269`
- **Artifact:** none; no production or verification input of a project changes
- **Reason:** the author asked for the four findings the BLD-2-C evidence left, on 2026-12-18.
- **Model and effort:** Fable 5.2; review rounds in Result.

## What changed

| Finding | Now |
|---|---|
| no test reads the lint values the shell's real entry writes | `test-production-artifacts.py` reads `celestina/scripts/verify-production.sh`: its `lint=` values are `ran`, `$stamp`, `dependent`, `narrowed`, and the landing parses each |
| `agent-context.py` skips a `frozen` that is not a date string | `project_registry.frozen_since` is the one reader; `agent-context.py` exits 1 with `<id>.frozen must be a date string "YYYY-MM-DD"`, the landing stops with the same text |
| the frozen notice is tested in `--full` only | also the tiered order, `--json` (stderr), a halted and frozen owner (announced once, as halted) and a wrong freeze |
| CI skips `RealWorkspaces` | `contracts.yml` fetches both workspaces before the hermetic fixtures, with `continue-on-error`: a failed fetch brings the skip back and never turns the workflow red |

## Procedure

```sh
python3 scripts/test-land-unit.py
python3 scripts/test-affected-crates.py
sh scripts/test-documentation-contract.sh
sh scripts/test-production-artifacts.sh
python3 scripts/test-preflight-budget.py
python3 scripts/test-version-contract.py
python3 scripts/test-session-checks.py
sh scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
sh scripts/check-documentation-contract.sh
python3 scripts/production_artifact.py check-inputs
```

## Result

- **Exit:** every command exit 0. `test-land-unit.py` 200 tests, `test-production-artifacts.py` 72, `test-affected-crates.py` 9.
- **Review:** one round, Opus 5.5 subagent at its default effort. Two important findings, both fixed: the
  new tests ran only in CI, so a later unit could land green and leave `main` red. Now the landing runs
  `test-affected-crates.py` for any `Cargo.toml`, `Cargo.lock` or `scripts/` change, and the shell value
  test lives in `test-production-artifacts.py`, which the landing already runs for a `*-production.sh`
  change. Minor, fixed: a halted owner's freeze is not validated by the agent context; the landing validates
  the owner's freeze too; a missing word in the workflows README.
- **Runs:** `test-land-unit.py` three times (the first had the new test inside another one; the third
  followed the review fixes).
- **Session checks:** not run; no Rust change. No smoke (no security path changes).

## Limits

- The CI step cannot run here. Whether the runner's cargo resolves both workspaces is known only from the
  first run on `main`; if it does not, the tests skip as before.

## Landing

- **Base revision:** `49fcf269ec637877425f2bc69b11b5e2cd931fbe`
- **Tier:** critical (sensitive path .github/workflows/README.md)
- **Check:** not applicable: the suite unit changes no registered production or verification input
- **Build:** none; no registered production input changed
