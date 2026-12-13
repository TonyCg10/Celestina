# Suite build structure — plan 2: landing tests in dev (BLD-1-E), one production target (BLD-1-C), template and size guard (BLD-1-D)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Take about 100 s of compilation out of every landing that runs the shell's tests, build Cuprita's production artifact on the dependencies the shell already compiled, and keep new crates small.

**Architecture:** Three ledger units, in this order. `BLD-1-E`: the landing's tests of the shell and of Cuprita build in the dev profile, in a test target the post-landing prune keeps and caps. `BLD-1-C`: Cuprita's production scripts build into the shell's target directory, and a guard keeps the two lockfiles aligned. `BLD-1-D`: the application template in the architecture standard and a guard on crate size.

**Tech Stack:** POSIX `sh` production scripts, Python 3 standard library (`scripts/build_trees.py`, new guards, `unittest` fixtures), Cargo, `docs/projects.toml`.

**Spec:** `docs/superpowers/specs/2026-12-12-suite-build-structure-design.md`, as changed by "Changes to the design" below. Baseline: `docs/evidence/2026-12-12-bld-1-a-baseline.md`.

## Changes to the design (need the author's approval with this plan)

1. **Order: E before C.** The baseline puts the shell library's test binary at 101 s in release against 5 s in dev after a one-line change, and the test run at 74 s against 81 s. No other lever is that large.
2. **`BLD-1-C` shares the target, not the workspace.** The baseline built Cuprita on the shell's target in 16.6 s against 66.6 s on its own, with two workspaces and two lockfiles as they are. A root workspace would add nothing to that figure and would cost: one lockfile as a production input of every project (a change to the fingerprint in `scripts/cargo_closure.py`), and new artifact paths in about 25 scripts and tests. The root workspace moves to the unit that moves the toolkit to its own project (ADR 0015 point 4), where manifests are rewritten anyway. The design's §1 rule "a toolkit crate has no feature a consumer turns on" and the crate `celestina-app-test` move with it.
3. **The shell's 21 integration tests stay 21 files.** In dev they build in 3.2 s together. The one-binary rule stays in the template for new crates.
4. **No automatic cap on the release profile.** `trim_session_target` ends by emptying profiles, which would delete sealed artifacts. Of the 46 GB in `celestina/target/release`, 43 GB is `deps/`, 14,075 files, mostly old test executables (2,003 of `celestina` alone). After `BLD-1-E` no test builds there, so it stops growing; the one-time cleanup is a command for the author (Task 4).

## Global Constraints

- Everything in plan 1's Global Constraints holds (worktrees only, commit subjects, no landing or push or `*-production.sh` by the session, `jobs = 3`, load under 8 before a measurement, no smoke against the live session).
- The compile rules of `BLD-1-B` apply to this plan's own sessions: `cargo check -p`, filtered tests, `session-checks.py` once at the end.
- The units' ledger rows live in `docs/plans/active/2026-11-25-cel-tracks-docs.md`; each unit edits its own row only, and rewrites its `Intended change` cell to what this plan delivers.
- Every unit here touches sensitive paths (`**/*-production.sh`, `scripts/*.py`, `docs/standards/`, `docs/projects.toml`): the critical tier, up to 3 review rounds.
- Constants: `TEST_TARGET_CAP_GIB = 12`; `CRATE_LINE_CAP = 20000`.
- Each unit's evidence repeats the baseline rows it claims to improve, with the same commands.

## Review Focus

1. **Tests no longer run on release code.** Overflow checks and `debug_assertions` are on in dev and off in release; a test that passes only with them off, or code under `cfg(not(debug_assertions))`, is no longer covered by unit tests. Task 1 lists every `debug_assertions` use in the shell, the toolkit and Cuprita and says for each what still covers it.
2. **The prune after a landing.** `build_trees.prune` removes every `debug` directory under a build root; if it removes the test target, every landing pays a cold dev build (Task 2).
3. **The stamp and the scope.** A small landing skips tests on a session stamp; the `verify-scope` file and the stamp digest must mean the same as before (Task 1).
4. **Two lockfiles drifting apart.** A shared target with different versions of one dependency still builds right, only twice; the guard must name the package and both versions (Task 6).
5. **A crate that is not a workspace member, a nested package, a halted project.** The size guard must count each tracked package once and skip halted projects (Task 8).

---

## BLD-1-E — the landing's tests in the dev profile

### Task 1: the verification scripts

**Files:**
- Modify: `celestina/scripts/verify-production.sh` (lines 139–155), `cuprita/scripts/verify-production.sh` (lines 22–27)
- Modify: `celestina/scripts/build-production.sh` (the comment at line 21 that explains the restore builds)
- Test: `celestina/tests/duty_files.rs` or whichever test reads the script as text (find with `grep -rn "verify-production" celestina/tests`); update the expected lines

**Interfaces:**
- Produces: in both scripts, `test_target=$project_root/target/tests`, and the tests run as `CARGO_TARGET_DIR="$test_target" cargo --config 'profile.dev.debug="line-tables-only"' --config 'profile.dev.package."*".debug=false' test --workspace --locked` (shell) and the same with `test --locked` (Cuprita): the sessions' dev profile, which `scripts/worktree.sh` writes. Clippy stays `--release` in the release target.
- Changed during execution (the coordinator, 2026-12-12): the plan first had plain `cargo test`. The canonical checkout has no `.cargo/config.toml`, so that built with full debug information: 14 GB after one cold build, over `TEST_TARGET_CAP_GIB`, and 79 s against 59 s cold. The two `--config` options keep the cap and make the landing's tests and the session's stamp run the same profile.
- Removes: the two restore builds after the shell's tests (lines 154–155) and Cuprita's (line 27): nothing builds in the release target with test features any more. The lock closure test (line 159) and the greeter build stay as they are, in release.

- [ ] **Step 1:** List every `debug_assertions`, `overflow` and `cfg!(debug` use under `celestina/src`, `celestina/crates`, `cuprita/src`, `celestina-rs/crates` (`rg -n`). For each, one line in the evidence: what it changes and what covers the release path (the smoke, a test that does not depend on it, or nothing). Stop and report if a security path (lock, polkit, keyring, greeter) behaves differently in release and only a unit test covered it.
- [ ] **Step 2:** Change the script-text tests first; run them (`cargo test -p celestina --test <name>`). Expected: fail.
- [ ] **Step 3:** Edit the scripts. Rewrite the comment block at 145–153 to say why no restore is needed now.
- [ ] **Step 4:** The script-text tests pass. `sh -n` on each script.
- [ ] **Step 5:** Commit.

### Task 2: the prune keeps and caps the test target

**Files:**
- Modify: `scripts/build_trees.py`, `docs/projects.toml` (`test_target = "celestina/target/tests"` for the shell, `"cuprita/target/tests"` for Cuprita), `scripts/project_registry.py` if it validates keys
- Test: `scripts/test-build-trees.py`

**Interfaces:**
- Produces: `test_targets(registry) -> tuple[str, ...]` (the registered `test_target` of every project that is not halted); `prune` skips every path at or below a test target and, after pruning, calls `trim_session_target(root / target, TEST_TARGET_CAP_GIB * 1024**3)` for each, adding what it removed to the report. A busy target (Cargo's lock held) is left alone.

- [ ] **Step 1: Failing tests:** a fixture with `x/target/debug` and `x/target/tests/debug` and `test_target = "x/target/tests"`: `prune` removes the first and keeps the second; with the test target over a small cap, its member artifacts go and the registered release artifact stays; a `test_target` outside the checkout or through a symlink is refused with `PruneError`; a halted project's test target is not touched.
- [ ] **Step 2:** `python3 scripts/test-build-trees.py`. Expected: the new tests fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `python3 scripts/test-build-trees.py`, `python3 scripts/test-production-artifacts.py`, `bash scripts/check-documentation-contract.sh`. Expected: pass.
- [ ] **Step 5:** Commit.

### Task 3: contract text and measurement

**Files:**
- Modify: `docs/standards/verification.md` (what a landing's tests prove: the dev profile, and that the release artifact is proved by the build, clippy, the lock closure test and the smoke), `docs/contracts/landing.md`, `celestina/AGENTS.md`, `cuprita/AGENTS.md` (the commands lists)
- Create: `docs/evidence/2026-12-12-bld-1-e-dev-tests.md`

- [ ] **Step 1:** Measure in the worktree, target `<worktree>/target/baseline`: cold `CARGO_TARGET_DIR=… cargo test --workspace --locked --no-run --timings` in `celestina/` (the figure the baseline lacks: what a landing pays when the test target was trimmed); then the baseline's Step 2 and 3 dev rows again.
- [ ] **Step 2:** A session may not run `celestina/scripts/verify-production.sh`. Run its changed commands by hand in the worktree, in order, and record each exit and time.
- [ ] **Step 3:** Write the texts and the evidence (before and after table against the baseline; the list of Task 1 Step 1; Limits: the first real landing is the first run of the edited scripts). `python3 scripts/session-checks.py celestina` once. Guards. Commit. Simulate the preflight; report the landing command.

### Task 4: the one-time cleanup, for the author (not run by the session)

- [ ] Put in the final report, after the unit has landed and one later landing has passed:

```sh
find /home/toni/CODIGO/CELESTINA/celestina/target/release/deps -type f -mtime +3 -delete
```

  and say what it does: deletes release build files untouched for three days (about 40 GB); the sealed binaries beside `deps/` stay; the next production build recompiles whatever it still needed, at most the cold 104 s.

---

## BLD-1-C — Cuprita's artifact on the shell's target

### Task 5: the production scripts

**Files:**
- Modify: `cuprita/scripts/build-production.sh` (line 17), `verify-production.sh` (clippy and the test target of Task 1), `deploy-production.sh` (line 14), `status-production.sh` (line 11)
- Modify: `docs/projects.toml` (Cuprita: `artifact_paths = ["celestina/target/release/cuprita"]`, `test_target = "celestina/target/tests"`; `artifact_manifest` stays `cuprita/target/production-artifact.toml`)
- Test: `scripts/test-production-artifacts.py`, `scripts/test-build-trees.py` where a fixture names Cuprita's paths

**Interfaces:**
- Produces: in each Cuprita script, `shared_target=$suite_root/celestina/target`, exported as `CARGO_TARGET_DIR` for release commands and `CARGO_TARGET_DIR="$shared_target/tests"` for the tests. No `.cargo/config.toml` is added: a session worktree's own config must keep deciding where session builds go.

- [ ] **Step 1:** Read how `production_artifact.py` and `build_trees.build_roots` derive roots from `artifact_paths` and `artifact_manifest`; if a project whose artifact is under another project's build root is refused, stop and report with the refusing line.
- [ ] **Step 2:** Failing fixture tests for whatever Step 1 shows must change; then the edits.
- [ ] **Step 3:** In the worktree, with `CARGO_TARGET_DIR=<worktree>/target/baseline`: build the shell's release binary, then Cuprita's; record Cuprita's time cold on its own target and warm on the shared one (baseline Step 5).
- [ ] **Step 4:** Commit.

### Task 6: the lockfile alignment guard

**Files:**
- Create: `scripts/check-lock-alignment.py`, `scripts/test-lock-alignment.py`
- Modify: `scripts/check-architecture-contract.sh` (one call, beside `check-smoke-paths.py` at line 667), `docs/standards/architecture.md` (two sentences)
- Create: `docs/evidence/2026-12-12-bld-1-c-shared-target.md`

**Interfaces:**
- Produces: `misaligned(base: Path, other: Path) -> list[tuple[str, str, str]]` (package, versions in base, versions in other) for every registry package present in both lockfiles whose version sets differ; path packages are ignored. `main` compares `cuprita/Cargo.lock` against `celestina/Cargo.lock`, prints one line per row and exits 1 when there is any. The pairs are a list in the script, one entry today.

- [ ] **Step 1: Failing tests:** equal locks give none; one package at two versions in one lock and one in the other is reported with both sets; a package in only one lock is not; a path package (no `source`) is not.
- [ ] **Step 2:** Run; expected fail. Implement. Run; expected pass.
- [ ] **Step 3:** Run the guard on the repository. Expected today: exit 0 (254 of Cuprita's 256 packages are in the shell's lock at the same version; the other two are `cuprita` and `image-webp`). If `image-webp` is in both at different versions, align Cuprita's lock with `cargo update -p image-webp --precise <the shell's>` and say so.
- [ ] **Step 4:** Evidence, guards, `session-checks.py cuprita` once. Commit. Simulate the preflight; report the landing command.

---

## BLD-1-D — the template and the size guard

### Task 7: the template

**Files:**
- Modify: `docs/standards/architecture.md` (a section `## Rust applications`, after "Decide location before writing"), `cuprita/AGENTS.md` (one line: Cuprita follows it)

- [ ] **Step 1:** Write the section from the design's §3, at most 30 lines: the binary crate with its window; `<app>-core` in `celestina-rs` with no toolkit dependency; a second view crate only past the cap, along the application's sections; copy per crate; one integration test binary per new crate (`tests/it/main.rs`); test support as a crate named under `[dev-dependencies]`; a new area of the shell is born as a crate under `celestina/crates/`; and the build facts of this plan (production builds share `celestina/target`, the lockfiles stay aligned).
- [ ] **Step 2:** Documentation and language guards; `python3 scripts/preflight_budget.py measure`. Commit.

### Task 8: the crate size guard

**Files:**
- Create: `scripts/check-crate-size.py`, `scripts/test-crate-size.py`, `scripts/crate-size-baseline.tsv`
- Modify: `scripts/check-architecture-contract.sh` (one call), `scripts/landing-tiers.toml` only if `scripts/*-baseline.tsv` does not already cover the new file (it does, as `uncounted` and `zoneless`)
- Create: `docs/evidence/2026-12-12-bld-1-d-template.md`

**Interfaces:**
- Produces: `crate_sizes(root: Path) -> dict[str, int]`: for every tracked `Cargo.toml` with a `[package]` (from `git ls-files`), keyed by its directory, the line count of the tracked `*.rs` files below it that are not below a nested package; packages of halted projects (the registry's flag) are left out.
- Produces: baseline rows `path<TAB>lines`. `main` exits 1 for: a crate over `CRATE_LINE_CAP` that has no row; a row whose crate is gone or is now at or under the cap. Growth of a listed crate is printed (`<path>: 228392 -> 229100 (+708)`) and never refused. `--update` rewrites the recorded lines of rows that exist.

- [ ] **Step 1: Failing tests** on a temporary git repository: an unlisted crate of 20,001 lines fails and one of 20,000 passes; a nested package's lines are not counted in its parent; a listed crate that grew passes and prints the growth; a row for a crate now under the cap fails; a halted project's crate is ignored.
- [ ] **Step 2:** Run; expected fail. Implement. Run; expected pass.
- [ ] **Step 3:** Generate the baseline from the repository. Expected rows: `celestina` (the shell package, about 240,000 with its tests), `celestina-rs/crates/grafita-core` (about 82,600), `celestina-rs/crates/celestina-shell` (about 29,200). Any other row is a finding: report it, do not hide it by raising the cap.
- [ ] **Step 4:** `bash scripts/check-architecture-contract.sh`. Evidence. Commit. Simulate the preflight; report the landing command.

---

## Chunks and models (heuristic estimate)

| Chunk | Model | Reasoning | Why |
|---|---|---|---|
| BLD-1-E · Tasks 1–3 | Opus 5.5 | medium | changes what every landing proves; the `debug_assertions` audit reaches the lock and polkit paths |
| BLD-1-E.R · final review | Sonnet 5.5 | high | a model other than the implementer; the diff is small and the plan names the risks |
| BLD-1-C · Tasks 5–6 | Sonnet 5.5 | medium | four scripts, registry paths and a small guard with tests first |
| BLD-1-C.R · final review | Opus 5.5 | high | production scripts and the registry are sensitive |
| BLD-1-D · Tasks 7–8 | Sonnet 5.5 | medium | a standard's section and a counting guard |
| BLD-1-D.R · final review | Opus 5.5 | high | a new guard every landing runs |

Two sessions, one after the other: E in a session that starts in Opus 5.5 (a sensitive unit), then C and D in a session in Sonnet 5.5. C is stacked on E while E has not landed (both edit `cuprita/scripts/verify-production.sh` and the registry). Review rounds: up to 3 for E, 2 for C and D.
