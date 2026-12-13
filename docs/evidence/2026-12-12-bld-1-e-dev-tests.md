# Evidence: the landing's tests in the dev profile (BLD-1-E)

- **Date:** 2026-12-12
- **Scope:** unit `BLD-1-E` of [plan 2](../superpowers/plans/2026-12-12-suite-build-structure-plan-2.md) of the build structure design (ADR 0017): `celestina/scripts/verify-production.sh`, `cuprita/scripts/verify-production.sh`, the comment in `celestina/scripts/build-production.sh`, `celestina/tests/lock_scripts.rs`, `celestina/tests/greeter_scripts.rs`, `scripts/build_trees.py`, `scripts/test-build-trees.py`, `docs/projects.toml` (`test_target`), `docs/standards/verification.md`, `docs/contracts/landing.md`, `docs/contracts/production-artifacts.md`, `celestina/AGENTS.md`, `cuprita/AGENTS.md`, and the repository copy of plan 2. Critical tier: production scripts, a landing script and the registry.
- **Environment:** worktree `suite-BLD-1-E`, stacked on `BLD-1-B` (`27274ee3`), which is stacked on `BLD-1-A` and U00; none of the three has landed. 8 cores, `jobs = 3`, `rustc 1.97.1` (the pinned toolchain). The session dev profile of `worktree.sh` unless a row says otherwise. Implementer: Opus 5.5, medium effort. Final review: Sonnet 5.5, high effort, `/code-review`.
- **Artifact:** not applicable (no release build; a session may not run the production scripts)
- **Session checks runs:** 2 (run 1 failed `cargo fmt` on this unit's test file; run 2 after that fix and the review's)

## What changed

- Both verification scripts build the tests in the dev profile in the project's `target/tests`:
  `CARGO_TARGET_DIR="$test_target" cargo --config 'profile.dev.debug="line-tables-only"' --config 'profile.dev.package."*".debug=false' test --workspace --locked` (Cuprita: `test --locked`). Clippy stays in release.
- The release rebuilds after the tests are gone: the shell's binary and the lock pair (shell), the binary (Cuprita). The tests no longer write into `target/release`, so nothing there needs putting back. The lock closure test (T-D1), the lock and greeter artifact checks and the greeter's production command stay, in release.
- The registry names `test_target` for the shell and Cuprita. `build_trees.prune` skips every registered test target and then trims each one of a project that is not halted to `TEST_TARGET_CAP_GIB = 12` with `trim_session_target` (members' artifacts first, the profile whole only if that is not enough; skipped while Cargo holds the lock). A test target outside the checkout, reached through a symbolic link or holding a registered artifact or manifest makes the prune refuse.
- **Changed from the plan during execution** (the coordinator chose option A on 2026-12-12): the plan's line was plain `cargo test`. The canonical checkout has no `.cargo/config.toml`, so that builds with full debug information, which measured 14 GB after one cold build (over the 12 GiB cap, so every prune would have emptied it) and 79 s against 59 s. The two `--config` options give the sessions' profile, so the landing's tests and a session's check stamp run the same profile. The plan copy records the change under Task 1's Interfaces.

## Task 1 Step 1: `debug_assertions` and overflow

`rg -n 'debug_assert|debug_assertions|overflow-checks|overflow_checks|debug-assertions' -g '*.rs' -g '*.toml' celestina cuprita celestina-rs/crates celestina-rs/Cargo.toml` (plus `cfg!(debug` and the word `overflow`, whose other hits are UI names, queue counters and test names):

| Use | What it changes | What covers the release path |
|---|---|---|
| `celestina-rs/crates/fluorita-engine/src/metadata.rs:275` `debug_assert_eq!` | an internal invariant check in Fluorita's tag rewrite | not in the shell's or Cuprita's closure; Fluorita's own verification is unchanged by this unit |
| `celestina-rs/crates/grafita-core/src/buffer.rs:79` `debug_assert!` | an invariant of Grafita's buffer | not in the shell's or Cuprita's closure; Grafita's verification is unchanged |
| `celestina/crates/celestina-greeter/tests/guards.rs:517-519` | macro names in a source guard's list | a text scan, the same in both profiles |

No `cfg(debug_assertions)`, `cfg!(debug_assertions)` or profile setting of `overflow-checks` or `debug-assertions` exists in the shell, its crates, `celestina-rs` or Cuprita, so no lock, polkit, keyring or greeter path behaves differently in release. Overflow checks are on in dev and off in release: a test that relied on wrapping would now fail, not pass, so the dev run is the stricter one. Third-party crates also run their own debug assertions in dev, which adds checks. The gate did not stop the unit.

## Procedure

```sh
# script-text tests, first red, then green
cargo test -p celestina --test lock_scripts --test greeter_scripts
sh -n celestina/scripts/verify-production.sh; sh -n cuprita/scripts/verify-production.sh; sh -n celestina/scripts/build-production.sh
python3 scripts/test-build-trees.py
python3 scripts/test-production-artifacts.py
bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-architecture-contract.sh
python3 scripts/session-checks.py celestina

# measurements, from celestina/ (Cuprita's from cuprita/); B = <worktree>/target/baseline
CARGO_TARGET_DIR=$B cargo test --workspace --locked --no-run --timings                 # cold, session profile
CARGO_TARGET_DIR=<worktree>/target/baseline-canonical cargo --config 'profile.dev.debug=2' \
    --config 'profile.dev.package."*".debug=2' test --workspace --locked --no-run       # cold, canonical profile
CARGO_TARGET_DIR=$B cargo test --workspace --locked --no-run --timings                 # after a touch of src/osd/mod.rs
CARGO_TARGET_DIR=$B cargo test --workspace --locked --no-run                           # after a touch of celestina-ui/src/lib.rs
CARGO_TARGET_DIR=$B cargo test --workspace --locked                                    # twice
# the scripts' changed commands as written, in celestina/target/tests and cuprita/target/tests
CARGO_TARGET_DIR=<project>/target/tests cargo --config 'profile.dev.debug="line-tables-only"' \
    --config 'profile.dev.package."*".debug=false' test --workspace --locked           # Cuprita: test --locked
# the lock's signal test alone, five times
CARGO_TARGET_DIR=$B cargo test -p celestina-lock --test signals -- --exact a_sigterm_right_after_the_spawn_does_not_kill_the_lock
```

Each figure is wall-clock seconds, one run, with the one-minute load just before it; a script waited for load under 8 before each. A touch appends a line and restores the content, as in the baseline.

## Result

- **Exit:** the script-text tests failed before the script edit (`the_verification_checks_the_greeter_artifact`, at the first binary) and pass after it (28 and 14 tests). `sh -n`: OK. `test-build-trees.py`: 34 tests OK (8 new: the test target kept under its cap, members trimmed over it with the release artifact kept, a halted project's test target untouched, a busy test target left alone, a test target outside the checkout refused, one through a symbolic link refused, the command printing a busy target, the list of test targets). All eight failed before the code (3 failures, 5 errors). `test-production-artifacts.py`: OK. Documentation and language contracts: OK. Architecture contract: OK. `session-checks.py celestina`: run 1 exit 1 (`cargo fmt --check`, the new lines of `lock_scripts.rs`, fixed with `cargo fmt`); run 2 exit 0, fmt 2.0 s, clippy 34.7 s, tests 133.1 s (cold `target/session-checks`, load 1.5), stamp written. `test-build-trees.py` has 35 tests after the review's fix.

### Before and after, against the baseline

| Row | Baseline release | Baseline dev | After (dev) |
|---|---|---|---|
| Tests, cold build, session profile | not measured | not measured | 59.5 s (load 3.4), target 5.9 GB with the later rows |
| Tests, cold build, canonical profile (full debug info) | not measured | not measured | 78.8 s (load 7.1), target 14 GB |
| Tests, cold build, the script's command in `celestina/target/tests` | not measured | not measured | 56.1 s build, 137.2 s with the run (load 4.9), 4.8 GB |
| `cargo test --workspace --no-run`, one line in `osd/mod.rs` | 101.4 s | 5.0 s | 6.0 s (load 7.2) |
| Library test binary in that build | 101.3 s | 4.9 s | 5.9 s |
| Same, one line in `celestina-ui/src/lib.rs` | not measured | 5.8 s | 7.2 s (load 7.9) |
| Test run, warm | 74.1 s (second run) | 80.8 s | 95.4 s exit 101, then 88.6 s (load 7.5 and 7.4); the script's command 81.3 s (load 2.7) |
| Library tests alone | 23.7 s | 29.0 s | 29.8 s and 29.1 s (3683 passed) |
| Cuprita's tests, the script's command | not measured | not measured | 20.3 s build, 22.0 s total cold (load 3.8), 984 MB, 180 passed; 1.7 s warm |

So a landing that changes a line of the shell pays about 6 s for the test build where it paid about 101 s, and about 7 s more for the run (81 s against 74 s). The two release rebuilds it no longer runs were cached relinks; they were not measured. A landing whose test target the prune trimmed pays a cold build of about 56 s.

All rows after the baseline's were taken with the author's game running (about 1.7 cores, frozen during the baseline), so the dev rows are slower than the baseline's by roughly the load; they are not a clean comparison.

### The lock's signal test

The first warm run failed `celestina-lock --test signals`, `a_sigterm_right_after_the_spawn_does_not_kill_the_lock` (`signals.rs:339`): after its 10 s deadline the lock process had one thread and an empty mask, so its startup had not finished. Load was 7.5 at the start of the run and above 12 a few minutes later (the game). The second run, the run of the script's command and five runs of that test alone (load 3.0 to 3.6) passed; the test alone takes 3.35 s each time, against the 10 s deadline of its startup wait. The same test is known to fail under load in `session-checks.py` runs. It is a risk this unit adds: the landing's tests now run the lock in the dev profile, which is slower than release, so a landing under heavy load can fail on this deadline where the release build passed.

### Backtraces

With the pinned profile a failing test still names its file and line: a throwaway crate built with the same two `--config` options and `RUST_BACKTRACE=1` printed `panicked at src/lib.rs:1:42` and frames `at ./src/lib.rs:1:42` and `at ./tests/it.rs:3:16`. The shell's failure above printed `panicked at crates/celestina-lock/tests/signals.rs:339:5`.

### Same profile as the sessions

Run over the test targets the session-profile build had filled, the script's command compiled nothing for Cuprita and only the `celestina` package for the shell (its two test files had changed), so the `--config` options give the same profile as the worktree's `.cargo/config.toml`. `session-checks.py` drops inherited `CARGO_PROFILE_*` variables and its stamp digest reads no environment; the options are on the verification script's command line, so the digest's inputs and the `verify-scope` lines mean what they meant.

## Limits

- No landing ran. The first real landing after this unit is the first run of the edited scripts in the canonical checkout, with its own prune.
- The release rows of the baseline were not measured again; the release steps that remain (build, clippy, T-D1, the checks, the smoke) did not change.
- Each figure is one run under the game's load; the dev rows are not comparable with the baseline's to the second.
- The trim of a real 12 GiB test target was not exercised; the fixtures cover the logic.
- `land-unit.py` prints only the freed size, not the prune's busy line; a busy test target at landing is silent there.
- Nothing ran against the author's session; no smoke, no nest.

## Review

Implementer Opus 5.5 (medium); `/simplify` and `stop-slop` in this session. Round 1 (Sonnet 5.5, high, `/code-review` over `unit/suite/BLD-1-B..unit/suite/BLD-1-E`, read only): no correctness defect; one important risk (the lock signal test's deadline in dev, recorded above) and eight nits. Fixed: the clippy comment in both scripts claimed a shared cache with the build; the prune now refuses a `test_target` that holds a registered artifact or manifest (a misplaced `celestina/target` would have let the trim empty the release profile), with a test. Round 2 (same reviewer, the fixes only): both correct; one nit, the contract did not name the new refusal, fixed. Defects found: 2 by the review, 1 by `session-checks` (format), 1 by the measurement (the test target over the cap with the canonical profile, which changed the plan's command).

## Follow-up

- The lock signal test's 10 s startup wait under load in dev: raise or scale it, or have the landing wait for a lower load before the tests. Not done here: the test belongs to the lock, and the coordinator asked only to record the risk.
- Cuprita's verification script has no script-text test; a return to `cargo test --release` there would pass unnoticed.
- No guard keeps `cfg(debug_assertions)` and `overflow-checks` out of the shell, its crates and Cuprita; today a grep found none.
- `land-unit.py` does not print the prune's busy line, and a refused `test_target` stops the whole prune with a warning.

After the unit has landed and one later landing has passed, the author can free the release target once:

```sh
find /home/toni/CODIGO/CELESTINA/celestina/target/release/deps -type f -mtime +3 -delete
```

It deletes the release build files untouched for three days (about 40 GB, mostly old release test executables); the sealed binaries beside `deps/` stay, and the next production build recompiles whatever it still needed, at most the cold 104 s.

## Landing

- **Base revision:** `43f0a08bf92dcc78f46492416d1f32a42c8f4e41`
- **Tier:** critical (sensitive path celestina/AGENTS.md)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:8a9a05d6ed12871e8330729ad916465277976fd6bf716d52057fc28aae49a04f, verification_fingerprint sha256:47518da582ffc3b6c54f045fcd40aef93544687d42a4cca9fea48dd244b9c85b; cuprita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:159aeb13bc433d64c68e1fde578e22df1ca034673431e1fcfc30919ea11dd513, verification_fingerprint sha256:139efc0c01c32b880e1bd0f959ac5ef1d809ccc64022cfb9d4304ff9a6c8a623
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh
