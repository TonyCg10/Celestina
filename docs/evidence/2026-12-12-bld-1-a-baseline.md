# Evidence: build and test baseline of the shell and Cuprita (BLD-1-A)

- **Date:** 2026-12-12
- **Scope:** `celestina/` (shell 1.85.0) and `cuprita/` (1.1.0) at `main` `c79d1db9` plus the documents of unit U00 (`90855508`); no source changed. Unit `BLD-1-A` of [the build structure design](../superpowers/specs/2026-12-12-suite-build-structure-design.md), ledger row in TRK-1.
- **Environment:** 8 cores, `jobs = 3` (`~/.local/share/cargo/config.toml`), `rustc 1.98.1`, worktree `suite-BLD-1-A`; the session dev profile of `worktree.sh` (line tables for workspace members, no debug information for dependencies). Builds in `<worktree>/target/baseline` (the shell, and Cuprita warm) and `target/baseline-cuprita` (Cuprita cold). The author's game was frozen before the run; no other session compiled. Model of the session: Sonnet 5.5, medium effort. Review: one round, a read of the figures against the raw results by the author of the unit (documents only, so no separate reviewer); it found two defects, a wrong load range and the evidence link in the wrong ledger column, both fixed before the commit.
- **Artifact:** not applicable (builds are measurements, nothing is deployed)

## Procedure

Every figure is wall-clock seconds from the shell's `time` (bash, `%R`), with the one-minute load average read just before the command. Each "one line" row ran a warm-up of the same command first, then touched `celestina/src/osd/mod.rs` (or `celestina/crates/celestina-ui/src/lib.rs` for step 4: append a blank line, restore the content, so only the mtime moves), then ran the measured command. A script ran them in order and waited for load under 8 before each; `/usr/bin/time` does not exist on this machine.

```sh
# celestina/, CARGO_TARGET_DIR=<worktree>/target/baseline
cargo build --release --locked --bin celestina --timings
cargo check
cargo build --release --locked --bin celestina
cargo clippy --workspace --release --all-targets --locked -- -D warnings
cargo test --workspace --release --locked --no-run --timings
cargo test --workspace --locked --no-run --timings
cargo test --workspace --release --locked        # twice
cargo test --workspace --locked                  # twice
# cuprita/
CARGO_TARGET_DIR=<worktree>/target/baseline-cuprita cargo build --release --locked --bin cuprita --timings
CARGO_TARGET_DIR=<worktree>/target/baseline         cargo build --release --locked --bin cuprita --timings
```

## Result

- **Exit:** every command exited 0.

### Step 1 — shell, cold, release

104.322 s (load 5.86). 317 units. The five slowest: `celestina` (the library and binary package) 29.7 s, `zbus` 17.5 s, `syn` 11.3 s, `celestina-shell` 8.6 s, `read-fonts` 8.0 s.

### Step 2 — shell, one line (touch of `osd/mod.rs`)

| Command | Time |
|---|---|
| `cargo check` | 1.487 s (load 2.49) |
| `cargo build --release --locked --bin celestina` | 32.763 s (load 2.38) |
| `cargo clippy --workspace --release --all-targets --locked -- -D warnings` | 16.457 s (load 2.30) |
| `cargo test --workspace --release --locked --no-run` | 101.423 s (load 2.86) |
| `cargo test --workspace --locked --no-run` (dev) | 5.045 s (load 4.07) |

From the timing reports of the two test builds:

| | Release | Dev |
|---|---|---|
| Library's test binary (`celestina "lib" (test)`) | 101.3 s | 4.9 s |
| Sum of the 21 integration test targets of `celestina` | 24.0 s | 3.2 s |
| Largest integration target | 4.4 s | 0.3 s |
| Sum of all units of the report | 192.7 s | 11.1 s |

### Step 3 — test run time (both builds warm; second of two runs)

| Profile | First run | Second run | Library tests alone |
|---|---|---|---|
| Release | 175.548 s (load 3.90) | 74.086 s (load 1.06) | 3683 passed in 23.7 s |
| Dev | 80.875 s (load 0.38) | 80.798 s (load 0.97) | 3683 passed in 29.0 s |

All 69 test binaries passed in both profiles; no test failed in one profile only. The first release run is slower than the second; the cause was not investigated.

### Step 4 — toolkit, one line (touch of `celestina-ui/src/lib.rs`)

| Command | Time |
|---|---|
| `cargo build --release --locked --bin celestina` | 33.567 s (load 1.48) |
| `cargo test --workspace --locked --no-run` (dev) | 5.842 s (load 2.12) |

The dev test build recompiled the library's test binary in 5.0 s and the whole report sums to 15.2 s.

### Step 5 — Cuprita

| Build | Time |
|---|---|
| Cold, own target (`target/baseline-cuprita`) | 66.647 s (load 2.19) |
| Warm, the shell's target (`target/baseline`) | 16.592 s (load 3.02) |

The cold report has 274 units, 190.3 s of unit time. The warm report has the same 274 units but 40.7 s of unit time: 262 units took under 0.05 s (92 in the cold run), and what rebuilt was `image` 6.8 s, `cuprita-core` 6.3 s, `cuprita` 5.3 s, `celestina-core` 3.8 s, `celestina-paint` 3.1 s, `celestina-ui` 3.0 s, `celestina-settings` 2.9 s, `celestina-wayland` 2.5 s, `celestina-image` 2.1 s and `celestina-app` 1.5 s. So the toolkit crates did not come out fresh from the shell's target: they were compiled again (different features or flags, which the design's §1 predicts), but the third-party crates were reused.

### Step 6 — disk

| Directory | Size |
|---|---|
| `target/baseline` (shell, release, dev, tests, Cuprita warm) | 7.8 GB |
| `target/baseline-cuprita` | 592 MB |
| canonical `celestina/target/release` | 46 GB |
| canonical `cuprita/target` | 2.2 GB |
| `../CELESTINA.worktrees/.cargo-target` (the shared session target) | 24 GB |

## Limits

- Each figure is one run, not an average. Load was 0.4 to 5.9 at each start (shown), under the plan's limit of 8.
- A touch moves the mtime and not the content: Cargo recompiles the touched crate and its dependants, but a real edit can change what incremental compilation and the dependants' fingerprints recompile. The one-line rows are therefore a floor for a content edit of the same file.
- The dev rows depend on incremental compilation in a warm target; a session whose target is cold, or whose branch differs much from the last build, pays more.
- The session dev profile (`worktree.sh` config) is not the canonical checkout's; the canonical production build uses release only.
- "Fresh" units in step 5 are counted as units under 0.05 s in the timing report, which is a heuristic, not Cargo's own fresh flag.
- Link time of the 21 binaries is not separated from compile time in `--timings`; the per-target figures include both.
- The design's counts (660 `cargo test` and so on) were not re-measured.
- No smoke, no nest and nothing against the author's session ran.

## Follow-up

Units `BLD-1-C`, `-D` and `-E` repeat the rows they claim to improve. Plan 2 uses these numbers: the library's release test binary (101 s) against dev (5 s) and the 21 integration targets (24 s against 3 s).

## Landing

- **Base revision:** `9085550829bd84a3dd93b606cc7444f690729bd0`
- **Tier:** documents (documents only; no production or verification input changed)
- **Check:** documents tier: no production input changed
- **Build:** none
