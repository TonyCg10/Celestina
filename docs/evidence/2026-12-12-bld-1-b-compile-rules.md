# Evidence: compile rules, Cuprita's session checks and the run record (BLD-1-B)

- **Date:** 2026-12-12
- **Scope:** unit `BLD-1-B` of [the build structure design](../superpowers/specs/2026-12-12-suite-build-structure-design.md) (ADR 0017): `scripts/session-checks.py`, `scripts/test-session-checks.py`, `scripts/land-unit.py` (`session_check_runs`, `close_session`), `scripts/test-land-unit.py`, root `AGENTS.md`, `celestina/AGENTS.md`, `cuprita/AGENTS.md`, `docs/standards/verification.md`, `docs/contracts/landing.md`, the two evidence templates. Critical tier: landing scripts and the root contract.
- **Environment:** worktree `suite-BLD-1-B`, stacked on `BLD-1-A` (`687dc219`) and U00 (`90855508`); Python 3.14. Implementer: Sonnet 5.5, medium effort. Final review: Opus 5.5, high effort, `/code-review`.
- **Artifact:** not applicable (no Rust changed, so no build and no real run of `session-checks.py`)
- **Session checks runs:** 0 (the unit changes no Rust and never ran the checks)

## Procedure

```sh
python3 scripts/test-session-checks.py
python3 scripts/test-land-unit.py
sh scripts/test-land-unit.sh
python3 scripts/preflight_budget.py measure
bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-architecture-contract.sh
```

The new tests were written first. Task 3: four tests failed before the code (plus two more that cover a record that cannot be written and a run whose inputs moved). Task 4: the three new tests failed with the implementation removed (2 failures, 4 errors across their subtests) and passed with it.

## Result

- **Exit:** all seven commands exit 0.
- `test-session-checks.py`: 18 tests, OK (6 new: passing run, failing run, run whose inputs moved, stamp with a record present, record that cannot be written, Cuprita's checks; the `known:` text now lists `celestina, cuprita`).
- `test-land-unit.py`: 195 tests, OK (3 new: counting valid lines, the printed count with and without the suffix, no line without a record). `test-land-unit.sh`: the same 195, OK.
- Budget: `root-agents` 16 377 bytes against its limit of 16 384. The section `## Compile rules` (12 text lines) needed more room than the file had, so five older passages were shortened without dropping a rule: the line-count bullet (the 799/801 sentence and the debt clause), the commit-detector sentence, the document list of "Documents and two delivery lanes" (now a pointer to `docs/governance/documentation.md`, which holds the table), the "Do not fragment" bullet (its sentence on short and long files) and preflight step 5 ("reuse existing contracts", which "Reuse and modularity" already says). `cuprita` is at 26 954 and `celestina` at 36 699 of their limits.
- Documentation, language and architecture guards: OK (the siderita inventory erratum is the existing excused one).

## Limits

- Cuprita's stamp is written like the shell's, but `cuprita/scripts/verify-production.sh` does not read it yet; a Cuprita landing runs its checks as before.
- No rule is enforced beyond the printed count: a count above 3 is reported, not refused, and a session can still compile as much as it likes.
- `session-checks.py` was not run for real (no Rust changed; the plan forbids it for this unit). Its `cuprita` command list is checked by a test that compares the three full commands, not by running Cargo; the test does not read `cuprita/AGENTS.md`.
- The count is of runs recorded in the worktree that the landing closes; a unit that compiled by other commands, or in another worktree, shows nothing.
- `scripts/test-documentation-contract.sh` and the other guard self-tests were not run.
- The author's global instructions get the same four rules from the coordinating session, outside this unit.

## Review

Round 1 (Opus 5.5, high, `/code-review`, read only): five Review Focus points hold. Defects of the unit, fixed: the templates and rules asked the evidence for the landing's count, which does not exist when the evidence is written (they now name the last `run N` line); this evidence called the Cuprita test a comparison with `cuprita/AGENTS.md` (it now compares the full commands) and counted three trimmed passages in `AGENTS.md` (five). Nits fixed: the `RUNS_FILE` comment, a dangling "It" in `verification.md`, and a note that the count sums every project. Deferred, below. Round 2: the fixes only, by the implementer.

## Follow-up

- Cuprita's checks do not run `cuprita-core`'s fmt, clippy and tests (the verification script does, from `celestina-rs`); fix that before Cuprita's verification reads the stamp.
- The record and the landing each hold their own copy of the file name and of "valid line"; one owner in `production_artifact.py` would remove it.
- A Ctrl-C is recorded as exit 1, and a failure to write the stamp still ends in a traceback (as before the unit).

Plan 2 (`BLD-1-C` to `BLD-1-E`) after the numbers of [the baseline](2026-12-12-bld-1-a-baseline.md). Read the stamp of Cuprita in its verification script when its landings start to use it.

## Landing

- **Base revision:** `5299dd8111833780501bad248f189afa29cce3cd`
- **Tier:** critical (sensitive path AGENTS.md)
- **Check:** not applicable: the suite unit changes no registered production or verification input
- **Build:** none; no registered production input changed
