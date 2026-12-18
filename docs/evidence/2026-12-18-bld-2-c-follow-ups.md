# BLD-2-C: the follow-ups of BLD-2-A

- **Date:** 2026-12-18
- **Scope:** small unit on sensitive paths (`maintenance`; the shell's verify entry, the landing library, the agent context)
- **Environment:** worktree `suite-BLD-2-C` on `97679453`
- **Artifact:** the shell's verification fingerprint changes (its verify entry); no production input changes
- **Reason:** the author asked for the follow-ups the BLD-2-A evidence left, on 2026-12-18.
- **Model and effort:** Fable 5.2; review rounds in Result.

## What changed

| Follow-up | Now |
|---|---|
| `verify-scope` records a narrowed or dependent run as `lint=ran` | the shell's entry writes `lint=narrowed` or `lint=dependent`; `landing.parse_verify_scope` reads them and `scope_covers` counts them as `ran` |
| `agent-context.py` does not announce a frozen project | a `FROZEN:` line opens the reading order of a path a frozen project owns (stderr with `--json`), after any `HALTED:` line; a halted project is not announced twice |
| no test pins a selection on the real workspaces | `test-affected-crates.py` `RealWorkspaces`: the shell (own path, toolkit crate, lockfile) and `celestina-rs`; skipped where `cargo metadata --offline` cannot resolve |
| the Rust Grafita's entry takes the dependent form | already so since GRA-RUST-2 (`grafita/scripts/verify-production.sh`); nothing to do |

- A narrowed or dependent record covers what `ran` covers: an artifact is current only on the same inputs,
  and what the run left out passed in the verification of that code.
- `scripts/session-checks.py` still checks the whole workspace: its stamp stands for the whole lint at the
  small tier, so it is not narrowed.

## Procedure

```sh
python3 scripts/test-land-unit.py
python3 scripts/test-affected-crates.py
sh scripts/test-documentation-contract.sh
sh scripts/test-production-artifacts.sh
python3 scripts/test-preflight-budget.py
sh scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
sh scripts/check-documentation-contract.sh
python3 scripts/production_artifact.py check-inputs
sh -n celestina/scripts/verify-production.sh
```

## Result

- **Exit:** every command exit 0. `test-land-unit.py` 200 tests, `test-affected-crates.py` 9.
- **Review:** one round, Opus 5.5 subagent at its default effort, no important finding. Fixed: the
  contract's coverage rule names the three run values; the real-workspace test clears the note variable.
  Left: no test reads the values the shell's real entry writes (a wrong one costs a verification, never
  skips one); `agent-context.py` skips a `frozen` that is not a string, which the landing refuses; the
  frozen notice is tested in `--full` mode only; CI skips `RealWorkspaces` (no registry cache).
- **Runs:** `test-land-unit.py` once.
- **Session checks:** not run; no Rust change. The shell's source guards that read its verify entry by text
  (`tests/lock_scripts.rs`, `tests/greeter_scripts.rs`) were read by hand, not run: the lines they look for
  are untouched, and the landing runs them. No smoke (no security path changes).

## Limits

- No real verification has written `narrowed` or `dependent` yet; this unit's landing verifies the shell
  whole, since its entry changed.
- The `RealWorkspaces` tests name crates of today's workspaces; renaming one of them updates the test.

## Landing

- **Base revision:** `976794538c94d1908f8f08acbe3ae3ca93d76f79`
- **Tier:** critical (sensitive path celestina/scripts/verify-production.sh)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again
- **Build:** celestina verify: verify-production.sh exit 0, tier critical, no smoke, crates celestina: -p celestina -p celestina-lock-verify -p celestina-wayland, 83 s, manifest source_fingerprint sha256:f1fd4c8903a1a4ccc02183f1f0cd01bf9c91d9479e9b106b582622a7d4865371, verification_fingerprint sha256:8062e0b2eeed78bfb9b9b08b82a5b8012ee3a4133aada05bb66626fef8908924
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
