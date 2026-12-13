# Suite build structure — plan 1: open the plan (U00), baseline (BLD-1-A), compile rules (BLD-1-B)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the build-structure work a place in the repository, measure what builds cost today, and make a session compile the whole verification once per unit.

**Architecture:** Three deliveries. U00 is one hand commit (documents) that records ADR 0017 and the design and adds the unit rows `BLD-1-A` to `BLD-1-E` to the ledger of the standing suite plan TRK-1 (the guard allows one active plan per owner, so no plan `build-structure` is opened). `BLD-1-A` is a documents-only ledger unit: measurements in an evidence file. `BLD-1-B` teaches `session-checks.py` Cuprita's checks and a per-worktree run record, makes the landing print the count, and writes the four compile rules where sessions read them.

**Tech Stack:** Python 3 standard library (`scripts/session-checks.py`, `scripts/land-unit.py`, `unittest` fixtures), Cargo, Markdown.

**Spec:** `docs/superpowers/specs/2026-12-12-suite-build-structure-design.md` (approved by the author on 2026-12-12). `BLD-1-C`, `-D` and `-E` get their own plans, written after `BLD-1-A`'s numbers exist.

## Global Constraints

- Repository text is English; the author is addressed in Spanish.
- Never edit the canonical checkout `/home/toni/CODIGO/CELESTINA`. Work in a session worktree: `scripts/worktree.sh open suite <UNIT>`.
- Session commits: `suite-maintenance: <Imperative> …`; `Add`, `Fix`, `Remove`, `Update` are safe first words. Check with `echo <one changed path> | python3 scripts/commit_scope.py --check "suite-maintenance: <subject>"`.
- In a worktree `core.hooksPath` points at the canonical checkout; a hand-sealed commit uses `git -c core.hooksPath=.githooks commit`.
- A unit changes a plan file only in its own ledger row. Never write a `## Landing` section in evidence.
- The session never runs `scripts/land-unit.py`, `git push`, a merge into `main` or any `*-production.sh`. It simulates the preflight, then hands the exact landing command to the coordinating session.
- Cargo: `jobs = 3` is already in `~/.local/share/cargo/config.toml`; never two sessions compiling; start a measurement only when `uptime` shows load under 8. Nothing runs against the author's live session; this plan runs no smoke and no nest.
- Measurement builds use `CARGO_TARGET_DIR=<worktree>/target/baseline` and `--locked`.
- The root `AGENTS.md` first tier has a budget: after editing it run `python3 scripts/preflight_budget.py measure` and stay inside it.
- This plan follows its own rule: `BLD-1-B` changes no Rust, so it runs only the Python test files it touches and never `session-checks.py` for real.

## Review Focus

1. **A failed run must be recorded too.** The count is of runs, not of passes; a session that ran the checks five times with four failures shows 5 (Task 3).
2. **The record must not move the stamp.** It lives under `target/`, which is no input; a run that writes it must still stamp (Task 3).
3. **A worktree without a record.** A documents unit never runs the checks; the landing prints nothing and exits as before (Task 4).
4. **An unreadable or half-written record.** A truncated last line (a killed run) is skipped, never an error in the landing (Task 4).
5. **Cuprita's checks from the right directory.** They run in `cuprita/`, with the worktree's own target, and refuse nothing the shell's accept (Task 3).

---

## U00 — record BLD-1 (hand commit, no ledger unit)

### Task 1: Open BLD-1

**Files:**
- Modify: `docs/plans/active/2026-11-25-cel-tracks-docs.md` (TRK-1): only the five rows below, after the last row
- Create: `docs/decisions/0017-one-workspace-and-compile-rules.md` (shape of `0013-development-speed.md`; accepted; 2026-12-12): one root workspace for the shell and the Rust applications, `celestina-rs` apart; compile rules; the application template and the 20,000-line cap; the shell is not split; the toolkit's move stays as ADR 0015 dates it
- Create: `docs/superpowers/specs/2026-12-12-suite-build-structure-design.md` (copy of the draft; **Status:** approved 2026-12-12; the input links become repository-relative)
- Create: `docs/superpowers/plans/2026-12-12-suite-build-structure-plan-1.md` (this plan)
- Modify: `ROADMAP.md` (a `## BLD-1 — Build structure` section before `## Project implementation fronts`; leave the checkpoint line at `TRK-1` unless the documentation guard asks otherwise), `STATUS.md` ("Active cross-project work"), `docs/decisions/README.md`

**Interfaces:**
- Produces: five rows in TRK-1's ledger (ids `BLD-1-A` to `BLD-1-E`, intended change as below plus the design, ADR 0017 and the approval date):

| Unit | Commit prefix | Status | Files / areas | Diffstat | Intended change | Automated evidence | Author validation |
|---|---|---|---|---|---|---|---|
| BLD-1-A | `suite:` | planned | — | — | Record the build and test baseline of the shell and Cuprita | — | None |
| BLD-1-B | `suite:` | planned | — | — | Add Cuprita's session checks, a run record the landing prints, and the compile rules | — | None |
| BLD-1-C | `suite:` | planned | — | — | Add the root workspace for the shell and the Rust applications | — | None |
| BLD-1-D | `suite:` | planned | — | — | Add the application template and the crate size guard | — | None |
| BLD-1-E | `suite:` | planned | — | — | Update the landing's tests to one integration binary and a capped release target | — | None |

- [ ] **Step 1:** `scripts/worktree.sh open suite BLD-1-OPEN`; create and modify the files above.
- [ ] **Step 2:** Run `bash scripts/check-documentation-contract.sh`, `python3 scripts/check-language-contract.py`, `bash scripts/check-architecture-contract.sh`, `python3 scripts/preflight_budget.py measure`. Expected: each exits 0.
- [ ] **Step 3:** Commit `suite-maintenance: Add the build structure plan BLD-1 with its design and ADR 0017`. Report the branch and the fast-forward command; stop.

---

## BLD-1-A — baseline (documents tier)

### Task 2: Measure and record

**Files:**
- Create: `docs/evidence/2026-12-12-bld-1-a-baseline.md` (from `docs/templates/evidence.md`)
- Modify: the plan's `BLD-1-A` row (evidence link)

Every figure is wall-clock seconds from `/usr/bin/time -f %e`, with the load average before it. Run each command from the directory named, with `CARGO_TARGET_DIR=<worktree>/target/baseline` unless a row says otherwise. "Touch" means appending and removing a blank line in the file named, so the content is equal and only the mtime moves.

- [ ] **Step 1: Shell, cold.** In `celestina/`: `cargo build --release --locked --bin celestina --timings`. Record the time and copy the five slowest units from `target/baseline/cargo-timings/cargo-timing.html`.
- [ ] **Step 2: Shell, one line.** After touching `celestina/src/osd/mod.rs` (or the module's first file), each from a state where the previous command of the same kind is finished: `cargo check`; `cargo build --release --locked --bin celestina`; `cargo clippy --workspace --release --all-targets --locked -- -D warnings`; `cargo test --workspace --release --locked --no-run --timings`; `cargo test --workspace --locked --no-run --timings`. Touch again before each. From the two timing reports record the library's test binary and the sum of the 21 integration test targets.
- [ ] **Step 3: Test run time.** With both test builds warm: `cargo test --workspace --release --locked` and `cargo test --workspace --locked`, twice each; record the second. Record any test that fails in one profile only.
- [ ] **Step 4: Toolkit, one line.** Touch `celestina/crates/celestina-ui/src/lib.rs`; repeat the release build and the dev `--no-run` of Step 2.
- [ ] **Step 5: Cuprita, twice.** In `cuprita/`: `cargo build --release --locked --bin cuprita --timings` with `CARGO_TARGET_DIR=<worktree>/target/baseline-cuprita` (cold, its own target), then the same with `CARGO_TARGET_DIR=<worktree>/target/baseline` (the shell's, warm). Record both and, from the second report, how many units were fresh.
- [ ] **Step 6: Disk.** `du -sh` of `target/baseline`, `target/baseline-cuprita`, the canonical `celestina/target/release`, `cuprita/target` and `../CELESTINA.worktrees/.cargo-target`.
- [ ] **Step 7:** Write the evidence: one table per step, the commands as run, the machine (8 cores, `jobs = 3`), and under Limits what a touch does not show (a real edit recompiles dependants by content) and that each figure is one run. Run the documentation and language guards. Commit `suite-maintenance: Add the build and test baseline of the shell and Cuprita`. Simulate the preflight; report the landing command (`--kind maintenance`).

---

## BLD-1-B — compile rules (critical tier: landing scripts and `AGENTS.md`)

### Task 3: `session-checks.py` — Cuprita and the run record

**Files:**
- Modify: `scripts/session-checks.py`
- Test: `scripts/test-session-checks.py`

**Interfaces:**
- Produces: `RUNS_FILE = "target/session-checks-runs.jsonl"` under the worktree root. One JSON object per line, appended when a run ends for any reason after `check_worktree` passed: `{"project": str, "tip": str (git rev-parse HEAD), "exit": int, "seconds": float, "stamped": bool}`.
- Produces: `FAST_CHECKS["cuprita"]`: `cargo fmt --all -- --check`; `cargo clippy --all-targets --locked -- -D warnings`; `cargo test --locked`, run from `cuprita/`.
- Produces: the last line a run prints, `session-checks: run N in this worktree` (N counts the file's valid lines, this one included).

- [ ] **Step 1: Failing tests**, in the fixture class's style (commands through `CELESTINA_SESSION_CHECKS_COMMANDS`):
  - `test_session_checks_records_a_passing_run`: after one passing run the file has one line with `exit == 0`, `stamped is True`, and stdout ends with `run 1 in this worktree`.
  - `test_session_checks_records_a_failing_run`: a failing command gives a line with its exit code and `stamped is False`; a second run prints `run 2`.
  - `test_session_checks_still_stamps_with_a_record_present`: a second passing run writes the same stamp name as the first.
  - `test_session_checks_knows_cuprita`: without the override, `fast_checks("cuprita")` returns three commands whose first words are `cargo fmt`, `cargo clippy`, `cargo test`; in `test_session_checks_refuses_a_project_without_fast_checks` (line 248) the expected text becomes `known: celestina, cuprita`.
- [ ] **Step 2:** `python3 scripts/test-session-checks.py`. Expected: the four fail.
- [ ] **Step 3:** Implement. The record is written in a `finally` around the command loop and the stamp; a record that cannot be written prints a warning and changes no exit code.
- [ ] **Step 4:** `python3 scripts/test-session-checks.py`. Expected: all pass.
- [ ] **Step 5:** Commit.

### Task 4: the landing prints the count

**Files:**
- Modify: `scripts/land-unit.py` (`close_session`, line 1734: read the record of the session worktree it is about to close, before closing it)
- Test: `scripts/test-land-unit.py`

**Interfaces:**
- Consumes: `target/session-checks-runs.jsonl` of Task 3.
- Produces: `session_check_runs(worktree: Path) -> int | None` (valid lines; `None` when the file is missing or unreadable; an unparsable line is skipped), and one printed line: `land-unit: session checks ran N time(s) in this unit's worktree`, followed by ` (more than 3: the evidence should say why)` when N > 3.

- [ ] **Step 1: Failing tests:** three lines give 3 and no suffix; five lines give the suffix; a missing file gives `None` and no line printed; a file whose last line is `{"proj` counts the lines before it.
- [ ] **Step 2:** `python3 scripts/test-land-unit.py`. Expected: the new tests fail.
- [ ] **Step 3:** Implement. Nothing here changes the landing's exit code.
- [ ] **Step 4:** `python3 scripts/test-land-unit.py` and `sh scripts/test-land-unit.sh`. Expected: pass.
- [ ] **Step 5:** Commit.

### Task 5: the rules in the documents

**Files:**
- Modify: root `AGENTS.md` (a section `## Compile rules`, the four rules of the design's §2 in at most twelve lines, naming `session-checks.py` and the run count)
- Modify: `celestina/AGENTS.md` ("Local verification": one line pointing at the rules), `cuprita/AGENTS.md` (the same, and that `python3 scripts/session-checks.py cuprita` exists), `docs/standards/verification.md` (the paragraph at line 173: Cuprita's checks, the run record, what the landing prints), `docs/contracts/landing.md` (the printed line)
- Modify: `docs/templates/evidence.md`, `docs/templates/evidence-light.md` (one field: `Session checks runs: N`)
- Create: `docs/evidence/2026-12-12-bld-1-b-compile-rules.md`
- Modify: the plan's `BLD-1-B` row

- [ ] **Step 1:** Write the texts. The four rules, verbatim in meaning: (1) while working, `cargo check -p <crate>` and `cargo test -p <crate> <filter>` only; (2) `session-checks.py <project>` once when the code is finished, again only after a fix from it or from the review; (3) a subagent runs rule 1 only; (4) no release build in a session unless the unit's proof needs the artifact.
- [ ] **Step 2:** `python3 scripts/preflight_budget.py measure`, the documentation, language and architecture guards, `python3 scripts/test-session-checks.py`, `python3 scripts/test-land-unit.py`. Expected: each exits 0.
- [ ] **Step 3:** Evidence: the test outputs, the budget figure, and under Limits that Cuprita's stamp is written and not yet read by `cuprita/scripts/verify-production.sh`, and that no rule is enforced beyond the printed count. Commit. Simulate the preflight; report the landing command (`--kind maintenance`, critical tier).

The author's global instructions (`~/.config/claude/CLAUDE.md`) get the same four rules from the coordinating session, outside this unit.

---

## Chunks and models (heuristic estimate)

| Chunk | Model | Reasoning | Why |
|---|---|---|---|
| U00 · open the plan | Sonnet 5.5 | medium | documents from templates and an approved design |
| BLD-1-A · baseline | Sonnet 5.5 | medium | commands and a table; long waits, no design |
| BLD-1-B · Tasks 3–5 | Sonnet 5.5 | medium | small Python changes with tests written first |
| BLD-1-B.R · final review | Opus 5.5 | high | landing scripts and `AGENTS.md` are sensitive paths; a model other than the implementer |

One session runs U00, then A and B in that order (A's builds and B's edits never at once with another compiling session). Review rounds: 1 for A, 2 for B.
