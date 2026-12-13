# Smoke: timed phases (SMK-1-A) and a blocking set at the critical tier (SMK-1-B) — design and plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Know what each smoke phase costs, and make a critical landing wait only for the phases that guard security and startup; the rest run in the background follow-up that already exists.

**Architecture:** Two ledger units. `SMK-1-A`: the smoke driver prints each phase's time, the wait for its minute window, and a closing table. `SMK-1-B`: at the critical tier the landing runs the blocking phases plus the phases its paths reach, and asks for the follow-up full verification of `main`, as lower tiers already do; a change to the smoke itself or to a shared or unclaimed shell input still runs the full smoke in the landing.

**Tech Stack:** POSIX `sh` (`celestina/scripts/smoke.sh`, `verify-production.sh`), Python 3 (`scripts/landing.py`, `scripts/land-unit.py`, `unittest` fixtures), Rust script tests (`celestina/tests/nest_run.rs`, `lock_scripts.rs`).

**Spec:** this file (the author approved the direction on 2026-12-12: `"muchas cosas creo que las debería probar yo mirando"`; the blocking set and the follow-up are the proposal he asked to have planned).

## Design

**What the smoke is.** 18 phases (the plan first said 19), about 35 nested niri runs. They prove what cannot be seen: exit status, no panic, a surface in its layer, no frame at rest, and that nothing reaches the real polkitd, logind or clipboard. None judges looks; that is the author's validation rows.

**Why it is slow.** Each case starts its own compositor; most phases measure frames at rest in a stretch that must not cross a minute, so each waits for its window of the minute (`phase_window`, `choose_next` already orders them to wait least); 61 fixed sleeps; `overview` takes 23 captures. No per-phase time is recorded anywhere.

**Approaches.**
- A. Drop phases and let the author look instead. Rejected: rest frames, real-service isolation and startup with every duty cannot be seen.
- B. **A blocking set at the critical tier, the rest in the follow-up (chosen).** No check is removed; the interaction and window phases stop holding the landing and are reported by `land-unit.py --followup` minutes later.
- C. Shorten the waits (a clock that does not redraw in the nest, signals instead of sleeps). Worth doing, but only with the numbers of `SMK-1-A`; it is the follow-up of this plan, not part of it.

**The blocking set** (`blocking_phases` in `scripts/landing-tiers.toml`): `polkit`, `keyring`, `clipboard`, `energy`, `cutover`, `notify`, `bar`. The rest (`wallpaper`, `glance`, `osd`, `launcher`, `keymap`, `overview`, `phone`, `media`, `connectivity`, `appwindow`, `cuprita`) run in the landing only when the unit's paths reach them (`# smoke-paths:`) or `--smoke` names them.

**Full smoke in the landing, still:** when a changed path is the smoke itself (`**/smoke*.sh`, `**/scripts/smoke/`, `celestina/scripts/nest-run.sh`, `celestina/scripts/dev-session.sh`) or a shell input that is shared or that no phase claims, exactly the rule medium and large use today. New list `full_smoke` in `landing-tiers.toml` for the first group.

**Anti-goal:** a landing that records `tier=critical` with a partial smoke and is later taken as fully verified. The scope file keeps the phase ids, and a later landing that needs a phase outside them verifies again.

## Global Constraints

- Repository text is English; the author is addressed in Spanish. Worktrees only; never the canonical checkout. The session never runs `land-unit.py`, `git push`, a merge or any `*-production.sh`; it simulates the preflight and hands over the landing command.
- Ledger rows go in `docs/plans/active/2026-11-25-cel-tracks-docs.md` (TRK-1), added by each unit as its own row with status `active` (a `planned` row stops the preflight), with the aliases `SMK-1-A` and `SMK-1-B`.
- Commit prefixes: `suite-maintenance:` for A (the ledger's prefix is `suite:`; the commit touches `celestina/` and `docs/`), `suite-maintenance:` for B.
- Never two smokes at once; a session runs a smoke only with `sh celestina/scripts/smoke.sh --binary <a release binary of its own worktree> --only <ids>` when a step says so, never against the author's session, and only with load under 8.
- Compile rules: `cargo check -p`, filtered tests, `session-checks.py celestina` once at the end of each unit.
- Both units touch sensitive paths: critical tier, up to 3 review rounds, final review by a model other than the implementer.

## Review Focus

1. **A critical landing recorded as full.** `verify-scope` must say which phases ran; the rule that decides whether a current artifact covers a later landing must compare phase sets at the critical tier too (Task 3).
2. **The follow-up not requested.** A critical landing with a partial smoke that does not ask for the follow-up leaves the other phases never run (Task 3).
3. **The follow-up running a partial smoke.** It must run the full one: it sets the tier and no phase list (Task 3, test).
4. **A unit that edits a phase file or `common.sh`.** It must get the full smoke in the landing (Task 3).
5. **Timing lines breaking readers.** `smoke: OK` must stay the last line; `land-unit.py`, the tests and the follow-up match on existing lines (Task 1).

---

## SMK-1-A — the smoke prints its times

### Task 1: the driver

**Files:**
- Modify: `celestina/scripts/smoke.sh` (the run loop, lines 366–395, and the header comment)
- Test: `celestina/tests/nest_run.rs` (the driver's tests)
- Create: `docs/evidence/2026-12-12-smk-1-a-smoke-times.md` (the root, as a suite plan's evidence)

**Interfaces:**
- Produces, per phase, after it passes: `smoke: phase ID passed in N s (window wait W s, attempts K)`; W is `window_wait` at the second the phase started, 0 for a phase without a window; it is the wait predicted at start, not the wait the phase then spends in its own loops (measured by the run in the evidence: 0 s everywhere by construction).
- Produces, before the line that gives the order: `smoke: times ID=N ID=N … total=T s` (one line, phases in run order).
- Keeps: every existing line and its position; `smoke: OK…` stays last.

- [ ] **Step 1: Failing tests** in the style the file already uses for the driver: the text of the driver holds both formats; if the file has a fixture that runs the driver over stub phases, one run prints one `passed in` line per phase and a `times` line whose ids are the run order, and the last line is unchanged.
- [ ] **Step 2:** `cargo test -p celestina --test nest_run`. Expected: the new tests fail.
- [ ] **Step 3:** Implement with `date +%s` around `run_phase`; no change to any phase file.
- [ ] **Step 4:** The tests pass; `sh -n celestina/scripts/smoke.sh`.
- [ ] **Step 5:** One real run for the numbers, in the worktree: build the release binary and the examples the phases need as `verify-production.sh` does, then `sh celestina/scripts/smoke.sh --binary <worktree>/celestina/target/release/celestina` once, load under 8, nothing else compiling. Evidence: the table of phases by time, window wait and attempts, and the share of the total that is window wait. If the session cannot run a full smoke (no nest environment), say so and leave the table to the unit's own landing log.
- [ ] **Step 6:** `session-checks.py celestina` once, guards, commit, simulated preflight, landing command.

---

## SMK-1-B — a blocking set at the critical tier

### Task 2: the lists

**Files:**
- Modify: `scripts/landing-tiers.toml` (`blocking_phases`, `full_smoke`), `scripts/landing.py` (`TierRules` loads both; unknown phase ids in `blocking_phases` are a `LandingError` naming them)
- Modify: `scripts/check-smoke-paths.py` (every id of `blocking_phases` is a phase file)
- Test: `scripts/test-land-unit.py`, `scripts/test-check-smoke-paths.py`

- [ ] **Step 1: Failing tests:** the rules load both lists; a `blocking_phases` id with no phase file fails the guard and the load.
- [ ] **Step 2–4:** run red, implement, run green. Commit.

### Task 3: the selection, the scope and the follow-up

**Files:**
- Modify: `scripts/landing.py` (`smoke_phases_for`, line 1231; the function that decides whether a recorded `verify-scope` covers a tier and phase set; where `LandState.followup` is set)
- Modify: `celestina/scripts/verify-production.sh` (line 109: `[ "$tier" != critical ] || smoke_only=` goes; at critical an empty `CELESTINA_SMOKE_ONLY` is still the full smoke)
- Modify: `scripts/followup-verify.sh` only if it passes a phase list today (it must not)
- Test: `scripts/test-land-unit.py`, `scripts/test-followup-verify.sh`, `celestina/tests/lock_scripts.rs` (the script-text test of the verification)

**Interfaces:**
- `smoke_phases_for(changed, "critical", …)` returns `None` (full) when a changed path matches `rules.full_smoke`, or is a shell input that is shared or unclaimed; otherwise `blocking_phases | claimed | extra`. Other tiers are unchanged.
- A critical landing whose smoke is not full sets `followup = "yes"`, as a landing below critical does.
- A recorded scope `tier=critical` with `smoke=<ids>` covers a later landing only when that landing's phases are a subset of the ids; `smoke=full` covers everything, as today.

- [ ] **Step 1: Failing tests:** critical with a path under `celestina/src/polkit/` gives the blocking set plus the phases that claim it; critical with `celestina/scripts/smoke/common.sh` gives `None`; critical with a shared shell input gives `None`; critical with only `scripts/land-unit.py` gives exactly the blocking set; that last landing sets `followup`; a scope `critical` + `polkit,bar` does not cover a landing that needs `overview`; the follow-up's command line carries the critical tier and no phase list; the script-text test expects the new line 109.
- [ ] **Step 2–4:** run red, implement, run green (`python3 scripts/test-land-unit.py`, `sh scripts/test-land-unit.sh`, `sh scripts/test-followup-verify.sh`, `cargo test -p celestina --test lock_scripts`). Commit.

### Task 4: the contract

**Files:**
- Modify: `docs/standards/verification.md` (the tier table's critical row and the follow-up paragraph), `docs/contracts/landing.md`, `celestina/AGENTS.md` (the smoke commands list: what blocks and what follows)
- Create: `docs/evidence/2026-12-12-smk-1-b-blocking-phases.md`

- [ ] **Step 1:** Critical row: "everything; the smoke's blocking phases and the phases the paths reach, the full smoke when the smoke itself or a shared or unclaimed shell input changed; the full verification of `main` follows in the background". Say what the author watches instead: `land-unit.py --followup`.
- [ ] **Step 2:** `session-checks.py celestina` once; documentation, language and architecture guards; `python3 scripts/preflight_budget.py measure`. Evidence with the tests' output and, from `SMK-1-A`'s table, the seconds the blocking set takes against the full smoke. Commit, simulated preflight, landing command.

---

## Chunks and models (heuristic estimate)

| Chunk | Model | Reasoning | Why |
|---|---|---|---|
| SMK-1-A · Task 1 | Sonnet 5.5 | medium | a few lines of `sh` and one measured run |
| SMK-1-A.R · final review | Opus 5.5 | high | the smoke driver is a sensitive path; a model other than the implementer |
| SMK-1-B · Tasks 2–4 | Opus 5.5 | medium | changes what a critical landing proves; the scope and follow-up rules are subtle |
| SMK-1-B.R · final review | Sonnet 5.5 | high | a model other than the implementer; the plan names the risks |

Two sessions, one after the other; B does not need A's code, only its table for the evidence.
