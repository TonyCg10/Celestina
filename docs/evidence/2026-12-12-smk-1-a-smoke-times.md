# Evidence: the smoke prints its times (SMK-1-A)

- **Date:** 2026-12-12
- **Scope:** unit `SMK-1-A` of [the plan](../superpowers/plans/2026-12-12-smoke-blocking-phases-plan.md): `celestina/scripts/smoke.sh` and `celestina/tests/nest_run.rs`. Critical tier: the smoke driver.
- **Environment:** worktree `celestina-SMK-1-A` from `main` 9dd92b0e. Implementer: Sonnet 5.5, medium effort. Final review: Opus 5.5, high effort, `/code-review`.
- **Artifact:** `celestina/target/release/celestina` built in this worktree (`CARGO_TARGET_DIR=celestina/target`, `jobs = 3`) with the lock pair, the greeter and the `fake-mpris-player` example. Not deployed.
- **Session checks runs:** 2 (run 1 failed `cargo fmt --check` on this unit's new tests; run 2 passed after `cargo fmt`)
- **Rebased on:** `main` 77e7fdfc, after the BLD-1-C and BLD-1-D landings.

## What changed

- `celestina/scripts/smoke.sh`: after a phase passes it prints `smoke: phase ID passed in N s (window wait W s, attempts K)`; before the order line it prints `smoke: times ID=N ... total=T s`. W is `window_wait` at the second the phase started (0 for a phase without a window; only the first attempt's wait). `smoke: OK` stays last. No phase file changed. `now_second` replaces the three inline lines that read the second.
- `celestina/tests/nest_run.rs`: two script-text tests (the per-phase line, the attempt counter, both loops going through `timed_phase`; the `times` line before the order line and the three verdict lines intact). `nest_run.rs` has no fixture that runs the driver over stub phases, so the format itself was also run over a stub `run_phase` by hand.

## Procedure

```sh
cargo test -p celestina --test nest_run the_smoke     # red, then green
sh -n celestina/scripts/smoke.sh
# release build in this worktree, then one full smoke, nothing else compiling or smoking
CARGO_TARGET_DIR=$PWD/celestina/target cargo build --release --locked --bin celestina
CARGO_TARGET_DIR=$PWD/celestina/target cargo build --release --locked -p celestina-lock -p celestina-lock-verify -p celestina-greeter
CARGO_TARGET_DIR=$PWD/celestina/target cargo build --release --locked --example fake-mpris-player
timeout -k 60 2700 sh celestina/scripts/smoke.sh --binary $PWD/celestina/target/release/celestina
python3 scripts/session-checks.py celestina
```

## Result

- **Tests:** the two new tests failed before the driver edit and pass after it; the nine `the_smoke…`/`term_ends…` tests of `nest_run` pass. `sh -n`: OK.
- **Smoke:** one full run, exit 0, `smoke: OK` last. Load at the start: 2.68 (one minute), nothing else running a smoke or a landing. The smoke runs **18** phases (`--list`); the plan says 19.

Order of run, seconds per phase, wait for its window and attempts (the pre-phase checks are not counted; the phases add up to the total):

| # | Phase | Seconds | Started at second | Window wait (s) | Attempts |
|---|---|---|---|---|---|
| 1 | `clipboard` | 30 | 20 | 0 | 1 |
| 2 | `launcher` | 7 | 50 | 0 | 1 |
| 3 | `energy` | 6 | 57 | 0 | 1 |
| 4 | `cutover` | 19 | 3 | 0 | 1 |
| 5 | `keymap` | 28 | 22 | 0 | 1 |
| 6 | `osd` | 25 | 50 | 0 | 1 |
| 7 | `overview` | 8 | 15 | 0 | 1 |
| 8 | `glance` | 29 | 23 | 0 | 1 |
| 9 | `keyring` | 5 | 52 | 0 | 1 |
| 10 | `polkit` | 6 | 57 | 0 | 1 |
| 11 | `notify` | 4 | 3 | 0 | 1 |
| 12 | `bar` | 5 | 7 | 0 | 1 |
| 13 | `wallpaper` | 10 | 12 | 0 | 1 |
| 14 | `connectivity` | 11 | 22 | 0 | 1 |
| 15 | `phone` | 32 | 33 | 0 | 1 |
| 16 | `media` | 26 | 5 | 0 | 1 |
| 17 | `appwindow` | 32 | 31 | 0 | 1 |
| 18 | `cuprita` | 44 | 3 | 0 | 1 |
| | **Total** | **327** | | **0** | |

- **The window wait column is 0 s for every phase, and it is not a measurement of the real wait.** It is `window_wait` computed at the second `choose_next` picked the phase, which picks the phase that waits least, so it is 0 by construction while some window is open. The real wait happens inside the phase, after its setup (the `date +%S` loops of `clipboard`, `cutover`, `keymap` and `phone`), and is part of the phase's seconds; this unit does not separate it. So the share of the total that is window wait is **unknown**, between 0 and the phases' seconds. Measuring it needs a helper in `scripts/smoke/common.sh` that times those loops, which changes phase files and is left to the follow-up plan (approach C). What the run does show: the 327 s are the phases' own time (fixed sleeps, captures and, for `cuprita`, a cargo build of Cuprita inside the phase, 44 s).
- **Slowest:** `cuprita` 44, `phone` 32, `appwindow` 32, `clipboard` 30, `glance` 29, `keymap` 28, `media` 26, `osd` 25: eight phases are 246 s, 75 % of the total.
- **The plan's blocking set** (`polkit`, `keyring`, `clipboard`, `energy`, `cutover`, `notify`, `bar`) took 6 + 5 + 30 + 6 + 19 + 4 + 5 = **75 s** of the 327 s in this run, 23 %; without `clipboard` it is 45 s.
- **Session checks:** run 2 exit 0: fmt, clippy and the workspace tests (131.1 s), stamp written, 168.5 s in all.

## Limits

- One run, one machine, load 2.7 at the start; the figures are one sample, not a distribution. No attempt was retried, so the retry path of the new line (`attempts` above 1) ran only in the hand test over a stub.
- A window wait inside a phase is not counted; the column is the wait predicted at start (see Result). A phase that fails, or that the host throttles three times, exits without printing its time or the `times` line.
- The cuprita phase's time includes its cargo build, which was warm in this worktree (the release example build had run); a cold build would show more.
- Nothing was run against the author's session; no landing, push or production script was run.
- Review: Opus 5.5, high, `/code-review`, round 1: one important finding (the window-wait conclusion below, fixed by rewording; the in-phase wait stays unmeasured), five minor (markers left blank, fixed; script-text tests cannot catch a wrong computation, accepted and stated; a failing phase prints no time, left for later; the plan copy's prefix, evidence path and phase count, fixed). Defects found: 1 important, 5 minor. Rounds: 1.

## Landing

- **Base revision:** `77e7fdfce0154087446a29ad407cf0f06990c566`
- **Tier:** critical (sensitive path celestina/scripts/smoke.sh)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: artifact digest or set does not match the recorded build; artifact is not verified yet; run verify-production.sh; tests or rules changed; run verify-production.sh again
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:8a9a05d6ed12871e8330729ad916465277976fd6bf716d52057fc28aae49a04f, verification_fingerprint sha256:8e1a99859a0db02e96d280a2c4e469445c4ac1c456d97bf18e1c4adb8b86a25e
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
