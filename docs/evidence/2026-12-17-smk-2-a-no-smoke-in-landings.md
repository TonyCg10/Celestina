# SMK-2-A: no smoke and no background verification in a landing

- **Date:** 2026-12-17
- **Scope:** small unit on sensitive paths (`maintenance`; the landing tool, its tier lists and the rules)
- **Environment:** worktree `suite-SMK-2-A` on `7a19b9a2`
- **Artifact:** not applicable (no production or verification input of any project changes)
- **Reason:** the author asked for it on 2026-12-17. Of the 55 landings with a recorded tier since 2026-11-24,
  32 were critical and 30 ran the full smoke; 12 of the critical ones were critical only because they touched a
  smoke script. The author keeps one exception: a unit that changes a security path.
- **Model and effort:** Fable 5.2; review rounds in Result.

## What changed

| Before | Now |
|---|---|
| medium, large and critical smoke the phases their paths reach, or the full smoke | no tier runs a smoke |
| critical always waits for `blocking_phases` | only a unit that changes a path of the new `security` list does |
| `--smoke` adds phases | `--smoke` names the only other phases a landing waits for |
| a landing below the full critical verification starts `followup-verify.sh` | no landing starts it; `land-unit.py --followup-start` does |
| `preflight` and `--followup` start again a request that never finished | neither starts anything |
| a delivery has a smoke and nest captures | neither; a nest is for a spike or a design prototype, or on the author's word |

- `landing.smoke_phases_for(changed, phase_map, rules, extra)` no longer takes the tier or the shell's inputs
  and never returns the full smoke.
- `security` in `scripts/landing-tiers.toml` is the first three groups of `sensitive`; a test keeps each
  pattern in both.
- The tiers, their names and their computation are unchanged: they still decide the stamp (small) and the
  artifact tool's tests (critical).
- `shared`, `full_smoke` and the `# smoke-paths:` map stay for `scripts/check-smoke-paths.py`; no landing
  reads them.
- `celestina/scripts/verify-production.sh` is unchanged: the landing always passes `CELESTINA_SMOKE_ONLY`
  (`none` or the ids), and a run by hand without it still smokes fully.

## Procedure

```sh
python3 scripts/test-land-unit.py
sh scripts/test-followup-verify.sh
python3 scripts/test-check-smoke-paths.py
python3 scripts/check-smoke-paths.py
python3 scripts/test-land-text.py
bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-architecture-contract.sh
```

## Result

- **Exit:** `test-land-unit.py` 200 tests OK (205 before: 13 tests of the path selection and the automatic
  follow-up removed, 8 added); the other three test files OK; the three contracts and `check-smoke-paths.py`
  exit 0.
- **Session checks:** not run; no Rust change.
- **Review:** one round, Opus 5.5 subagent at its default effort (read by hand; a subagent cannot run
  `/code-review`); 3 important and 6 minor findings, below. The fixes were checked by the session's tests, with no
  second reviewer.

## Limits

- No real landing has run with the new selection; this unit's own landing is the first (suite unit, no
  registered input: it builds and smokes nothing either way).
- `--followup-start` ran only in the fixture, with the fixture's launcher.
- The security exception was read in tests with the real lists, not exercised in a nest.
- The Qt applications still in the suite (`calcita`, `fluorita`, `grafita`, `siderita`) keep the 8-second
  offscreen start of their own `verify-production.sh`, and `celestina-style` its offscreen gallery: no nest,
  not touched.
- Nothing verifies `main` with the full smoke unless the author starts it.
- `shared`, `full_smoke` and the path map are kept only by a guard; removing them is not part of this unit.

## Review

Fixed here:

- `--followup-start` ran from a session worktree, whose copy of the runner refuses itself after the tool had
  printed `started`: it is now refused there, as a landing is.
- `--followup-start` for a commit with a result printed `started` and ran nothing (the runner skips it): an
  inconclusive result is removed first, a passed or failed one is refused, and so is a start while a run
  holds the lock.
- `preflight` told the author that the next landing would start an inconclusive run again: it names
  `--followup-start`.
- Stale comments on `LandState.smoke`, `LandState.followup`, the follow-up block and `followup_running`; an
  unused import in the tests; a test whose name suggested other tiers request the verification.

## Follow-up

- `celestina/scripts/verify-production.sh`, lines 97 to 105: its comment still describes the path selection.
  Fix it with the next change to the shell; editing it here would make every landing verify the shell again.
- Security paths that are on neither `security` nor the first three groups of `sensitive` (the gap is older
  than this unit): `celestina/tests/keyring_guards.rs`, `celestina/tests/greeter_scripts.rs`,
  `celestina/tests/connectivity_secret_guard.rs`, `celestina/crates/celestina-wayland/tests/lock_signals.rs`,
  `celestina/crates/celestina-wayland/tests/lock_profile.rs`, `celestina/crates/celestina-ui/tests/secret.rs`,
  `celestina/scripts/greeter-rehearsal.sh`, `celestina/src/connectivity/secret_join.rs`,
  `celestina/crates/celestina-app-kit/src/secret.rs`. The author decides whether they join the exception.
- `--smoke` is ignored without a word when no project with phases is affected (a `suite` unit that changes
  only `celestina/contrib/pam.d/`, for one, is no input of the shell and waits for no phase).
- `scope_covers` still accepts `None` (the full smoke) for a tier it does not know; no caller passes it.

## Landing

- **Base revision:** `7a19b9a2386cc7e9e974bb0c77a9610884136064`
- **Tier:** critical (sensitive path celestina/AGENTS.md)
- **Check:** not applicable: the suite unit changes no registered production or verification input
- **Build:** none; no registered production input changed
