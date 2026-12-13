# Evidence: a blocking set of smoke phases at the critical tier (SMK-1-B)

- **Date:** 2026-12-12
- **Scope:** unit `SMK-1-B` of [the plan](../superpowers/plans/2026-12-12-smoke-blocking-phases-plan.md), Tasks 2 to 4: `scripts/landing-tiers.toml`, `scripts/landing.py`, `scripts/land-unit.py`, `scripts/check-smoke-paths.py`, the comment of `scripts/followup-verify.sh`, `celestina/scripts/verify-production.sh`, their tests (`scripts/test-land-unit.py`, `scripts/test-check-smoke-paths.py`, `celestina/tests/lock_scripts.rs`), `docs/standards/verification.md`, `docs/contracts/landing.md` and `celestina/AGENTS.md`. Critical tier: landing scripts, a production script and the rules.
- **Environment:** worktree `suite-SMK-1-B`, stacked on `SMK-1-A` (built on `f28d6734`, rebased on its final tip `f790c809`, over main `77e7fdfc`), which has not landed. Implementer: Opus 5.5, medium effort. Final review: Sonnet 5.5, high effort, `/code-review`.
- **Artifact:** not applicable (no release build, no smoke and no nest: the unit is proved with fixtures).
- **Session checks runs:** 3 (see Result: runs 1 and 2 failed on `cargo fmt --check`, the third passed).

## What changed

- `scripts/landing-tiers.toml` has two new lists. `blocking_phases` holds `polkit`, `keyring`, `clipboard`, `energy`, `cutover`, `notify` and `bar`. `full_smoke` holds `celestina/scripts/smoke*.sh`, `celestina/scripts/smoke/`, `nest-run.sh`, `dev-session.sh` and every other file of `celestina/scripts` the smoke names: `dev-session.kdl`, `lock-rehearsal.sh`, `fake-melibea.py`, `cutover-config-probe.sh`, `wallpaper-backdrop-probe.sh`, `wallpaper-layers-probe.sh` (the last six added after review round 1). `TierRules` requires both, like every other list.
- `smoke_phases_for` at critical returns the blocking phases, the phases the unit's paths reach and the `--smoke` ids. It returns `None` (the full smoke) when a path matches `full_smoke`, whether or not it is a production input, or when a shell input is shared or claimed by no phase, as medium and large already did. A `blocking_phases` id that no phase file declares is a `LandingError` naming it; `land-unit.py` stops at `build_if_stale` with it.
- `scope_covers` at critical compares phase sets: a scope `tier=critical`, `lint=ran`, `smoke=<ids>` covers a critical landing whose phases are a subset of the ids, and `smoke=full` covers every set. An unknown tier still needs the full smoke.
- `land-unit.py` hands the critical tier's phases to the verification in `CELESTINA_SMOKE_ONLY`, as it does for medium and large. The follow-up rule is unchanged and now fires at critical too: it asks whether the shell's scope covers a critical landing that needs the full smoke, which a partial critical scope does not.
- `celestina/scripts/verify-production.sh` no longer empties `CELESTINA_SMOKE_ONLY` at critical. An empty value is still the full smoke, which is what `scripts/followup-verify.sh` passes (`CELESTINA_VERIFY_TIER=critical CELESTINA_SMOKE_ONLY=`); that script is unchanged except its head comment.
- `scripts/check-smoke-paths.py` refuses a `blocking_phases` id that is no phase file the driver lists, and a top-level file of `celestina/scripts` that a `full_smoke` file names while `full_smoke` leaves it out (`helper_errors`, added after review round 1).
- `--smoke` now adds phases at critical too (the plan's `blocking | claimed | extra`); its help and the contract say so.
- **Changed from the plan:** the plan put the unknown-id check in `TierRules`' load. `tier_rules` reads only the TOML file (fixtures point it at a file with no tree beside it), so the check runs where the rules meet the phase files: in `smoke_phases_for` at critical, and in `check-smoke-paths.py`.

## Review Focus, each with its test

| Plan's focus | Test |
|---|---|
| 1. A critical landing recorded as full | `test_scope_covers_a_critical_landing_only_with_its_phases`; `test_a_partial_critical_artifact_does_not_cover_a_landing_that_needs_another_phase` (a `critical/ran/bar` artifact is verified again for a landing that needs `overview`) |
| 2. The follow-up not requested | `test_a_critical_landing_smokes_its_blocking_phases_and_asks_for_the_followup` (scope `critical/ran/bar,osd`, `requested` holds the landed sha) |
| 3. The follow-up running a partial smoke | `scripts/test-followup-verify.sh`, the existing assertion that both entries run with `tier=critical smoke=` (empty) while the caller's shell holds `CELESTINA_SMOKE_ONLY=osd CELESTINA_VERIFY_TIER=small`; `verification_smokes_the_phases_the_landing_names_at_every_tier` in `lock_scripts.rs` (empty is still `smoke=full`) |
| 4. A unit that edits a phase file or `common.sh` | `test_critical_runs_the_full_smoke_when_the_smoke_itself_changes` (driver, `common.sh`, a phase file, `vptr.py`, `nest-run.sh`, `dev-session.sh`, the six helpers; `selenita/scripts/smoke.sh` runs only the blocking phases); `test_check_smoke_paths_refuses_a_smoke_helper_left_out_of_full_smoke`; `test_a_critical_landing_that_changes_a_phase_file_smokes_fully` (fixture landing, scope `critical/ran/full`, no follow-up) |
| 5. Timing lines breaking readers | SMK-1-A's (Task 1); nothing here reads the smoke's output |

The plan's other Task 3 cases: `test_critical_runs_the_blocking_phases_and_the_phases_its_paths_reach` (`celestina/src/polkit/`), `test_critical_runs_the_full_smoke_for_a_shared_or_unclaimed_shell_input`, `test_critical_with_only_landing_tools_runs_exactly_the_blocking_phases` (`scripts/land-unit.py`). Task 2: `test_tier_rules_read_the_blocking_phases_and_the_full_smoke_paths`, `test_critical_refuses_a_blocking_phase_with_no_phase_file`, `test_check_smoke_paths_refuses_a_blocking_phase_with_no_phase_file`. `test_critical_tier_verifies_again_a_small_scope` now expects `critical/ran/bar` (the fixture's blocking phase) where it expected `full`.

## Procedure

```sh
python3 scripts/test-land-unit.py -k critical -k blocking -k full_smoke -k tier_rules -k followup -k smoke -k scope   # red, then green
python3 scripts/test-check-smoke-paths.py                                                                             # red, then green
python3 scripts/test-land-unit.py
sh scripts/test-land-unit.sh
sh scripts/test-followup-verify.sh
sh -n celestina/scripts/verify-production.sh; sh -n scripts/followup-verify.sh
cargo test -p celestina --test lock_scripts
bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-architecture-contract.sh
python3 scripts/preflight_budget.py measure
python3 scripts/session-checks.py celestina
```

## Result

- Red before the code: the filtered run failed 7 tests and errored 1; `test-check-smoke-paths.py` failed the new blocking-phase test (exit 0 where 1 was expected).
- Green after the code, on `a5348a3e` (the simplify commit `d2d73979` changed one test's helper; its filtered tests passed again):
  - `python3 scripts/test-land-unit.py`: `Ran 205 tests`, one failure: `test_a_suite_unit_lands_through_the_real_guards_and_hooks`, whose fixture commit ran the documentation contract against the ledger row's link to this record before the record existed. With the record written, that test: `OK`. `sh scripts/test-land-unit.sh` runs the same file (same result).
  - `sh scripts/test-followup-verify.sh`: `test-followup-verify: all tests passed`.
  - `python3 scripts/test-check-smoke-paths.py`: `Ran 13 tests`, `OK`.
  - `sh -n` of `verify-production.sh` and `followup-verify.sh`: exit 0.
  - Documentation contract `OK`; language contract `OK (128 legacy file(s) ratcheted)`; architecture contract `OK`.
  - `python3 scripts/preflight_budget.py measure`: every row under `scripts/preflight-baseline.tsv` (`celestina` 37207 of 40960, `suite` 33187 of 40960, `root-agents` 16374 of 16384).
  - `cargo test -p celestina --test lock_scripts`: `test result: ok. 15 passed; 0 failed`, run after the landings in flight ended (load 1.0).
- After review round 1 and the rebase on `f790c809`:
  - `python3 scripts/test-land-unit.py`: `Ran 205 tests`, `OK`.
  - `python3 scripts/test-check-smoke-paths.py`: `Ran 14 tests`, `OK`; `python3 scripts/check-smoke-paths.py`: OK. With `fake-melibea.py` taken out of `full_smoke` by hand, the guard fails naming it (exit 1).
  - `sh scripts/test-followup-verify.sh`: all tests passed. Architecture contract `OK`. Preflight budget: every row under its baseline (`suite` 33187).
- `python3 scripts/session-checks.py celestina`:
  - Run 1 (on `88e8c23c`): exit 1 at `cargo fmt --all -- --check`: a long `assert!` in this unit's `lock_scripts.rs` test, and `nest_run.rs:1248` of SMK-1-A. Fixed: `rustfmt` of the test here; SMK-1-A formatted its own file (`a4ae882d`).
  - Run 2 (on `6c3ed0ae`, rebased on `ffa2635d`): exit 1 at the same step, `nest_run.rs:1248` only; SMK-1-A's fix landed on its branch after that base.
  - Run 3 (on `a2e31cf1`, rebased on SMK-1-A's `f790c809`; the later commit changes only this record): exit 0. fmt 2.0 s, clippy 34.1 s, `cargo test --workspace` 130.3 s, stamp written, 166.5 s in all.

## Blocking set against the full smoke

From SMK-1-A's table (`docs/evidence/2026-12-12-smk-1-a-smoke-times.md`), one full smoke, load 2.7 at the start, one sample: the full smoke took **327 s**; the blocking set took polkit 6 + keyring 5 + clipboard 30 + energy 6 + cutover 19 + notify 4 + bar 5 = **75 s** (23 %). Each phase's seconds include its own wait for a window inside the phase; SMK-1-A did not separate that wait. A critical landing whose paths reach no other phase waits about 75 s of smoke instead of 327 s; the phases its paths reach add their own seconds. The figure leaves out the smoke's fixed start (build check, nest start) outside the phases, which SMK-1-A did not time.

## Review

- Implementer: Opus 5.5, medium effort. `/simplify` and `stop-slop` in the session before review.
- Round 1, Sonnet 5.5, high effort, `/code-review`: one defect. `full_smoke` left out the helpers the phases run (`fake-melibea.py`, `dev-session.kdl`, the wallpaper and cutover probes): a critical unit that changed one would have smoked only the blocking phases. Fixed in `6c3ed0ae` with the `helper_errors` guard and tests. Nits fixed: `**/smoke*.sh` matched other projects' smoke scripts (narrowed to `celestina/scripts/`); the `shared` comment said "below critical"; the `verify-production.sh` comment on a run by hand. Nit left: the `lock_scripts.rs` test pins literal lines of the script.
- Round 2, same reviewer setup, rereading `6c3ed0ae` only: no defect. Nits left (see Limits).
- Defects found: 1, in round 1.

## Limits

- No smoke, no nest, no release build: the blocking selection never ran against a real smoke. `verify-production.sh`'s change is checked by the `lock_scripts.rs` line test and the landing fixtures' double, not by a real verification.
- `celestina/scripts/verify-production.sh` and the other `*-production.sh` are not in `full_smoke` (the plan's choice): a critical unit that changes only them smokes the blocking phases and leaves the rest to the follow-up.
- The guard matches file names as substrings and reads only the top level of `celestina/scripts`. `lock-rehearsal.sh` and `wallpaper-backdrop-probe.sh` appear only in comments of `smoke.sh` and `nest-run.sh`, so the guard requires them and a change to them runs the full smoke (safe, slower). A short helper name inside a longer one, or a helper in a new subdirectory, would slip past (none today).
- The blocking set's time is one sample from SMK-1-A.
- A partial critical artifact always asks for the follow-up; nothing here measured how often the follow-up then finds a failure the blocking phases missed.

## Landing

- **Base revision:** `1b369dacc09f22a25c13db6e8bb53f20ded57604`
- **Tier:** critical (sensitive path celestina/AGENTS.md)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again
- **Build:** celestina verify: verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:8a9a05d6ed12871e8330729ad916465277976fd6bf716d52057fc28aae49a04f, verification_fingerprint sha256:b1a8e8467707528dbf8a821d23e37bcfe1b684ff6e09122cb54100ec4e31fd19
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
