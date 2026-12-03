# Evidence: run only the smoke phases a unit's paths reach (DEV-4-C)

- **Date:** 2026-12-03
- **Scope:** ordinary unit on sensitive paths (`scripts/`,
  `celestina/scripts/`, `docs/standards/`, `docs/contracts/`); `DEV-4-C`: a
  `# smoke-paths:` line in each of the 15 phase files, `shared` in
  `scripts/landing-tiers.toml`, the guard `scripts/check-smoke-paths.py` run
  by `check-architecture-contract.sh` and its tests, the phase choice in
  `scripts/landing.py` and `scripts/land-unit.py`, `none` in the shell's
  verify script, the norms, the DEV-4-C plan opened and closed here, the root
  roadmap and status
- **Environment:** worktree `suite-DEV-4-C` on `88a7111b` (DEV-4-B)
- **Artifact:** not built here; the shell's verify script and smoke phases
  are its verification inputs, so the next shell landing verifies again

## Procedure

```sh
python3 scripts/test-land-unit.py -k tier
python3 scripts/test-land-unit.py -k smoke
python3 scripts/test-land-unit.py -k scope
python3 scripts/test-check-smoke-paths.py
python3 scripts/check-smoke-paths.py
sh scripts/test-land-unit.sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
sh scripts/check-documentation-contract.sh
sh -n celestina/scripts/verify-production.sh
sh celestina/scripts/smoke.sh --list
(cd celestina && cargo test --locked --test duty_files --test nest_run --test lock_scripts)
python3 scripts/check-staged-units.py --root . docs/inventories/2026-12-02-landing-tiers-c/DEV-4-C.numstat.tsv
```

## Result

- **Exit:** every command exits 0. `test-land-unit.py`: 179 tests; the
  medium tier runs the phases its paths claim, the large tier adds `bar` and
  `overview`, a shared or unclaimed shell input runs the full smoke, a
  claimed example or fixture selects its phase, a path outside the shell's
  inputs forces nothing, a medium unit with no phase passes `none`.
  `test-check-smoke-paths.py`: 12 tests, positive and negative trees. The
  Rust tests that read the smoke scripts as text: 8, 12 and 28 passed.
  `smoke.sh --list` prints the same 15 ids.
- **Map:** `shared` holds the toolkit crates, the entry files (`app.rs`,
  `main.rs`, `lib.rs`, `bus.rs`, `bus_signal.rs`, `command.rs`,
  `message.rs`, `metrics.rs`), `providers/`, `sheet/`, `island/`, `pieces/`,
  `copy.rs`, `scrolling.rs`, `catcher.rs`, `test_support.rs`, the lock and
  greeter crates, `celestina-shell`, `celestina/Cargo.toml` and
  `celestina-style/`. Each phase claims its own modules and, closed under
  `crate::` uses, every module they use; leaves such as `bar`, `keymap`,
  `glance`, `osd` and `notify` reach two or three phases, while `energy/`,
  `capture/`, `wallpaper/` and `tray/`, used across the shell, reach most.
- **Review:** 2 rounds (Fable 5.2, high), then the session's own fix. Round
  1: the map claimed modules for one phase that every phase draws (`island/`,
  `pieces/`, `copy.rs`, `scrolling.rs`, `catcher.rs`, now shared), `capture/`
  on a phase that never captures (now `overview`), helpers used across
  modules, `cutover` claiming none of the duties it turns on, and claimed
  examples and fixtures falling to no phase. Round 2: three uses through
  grouped imports (`use crate::{...}`) still missed. The session then
  replaced the hand-made file list with a rule the guard enforces (a phase
  that runs a module claims whole every module it uses, grouped imports
  included) and closed the map under it.

## Limits

- Uses are read from `crate::` text; a use through `super::` across top
  modules, a re-export or a macro is not seen. The full verification of
  `main` that `DEV-4-E` adds covers what a missed use would skip.
- The shell's real verify script and smoke did not run here; the fixtures
  stand in. The first medium or large shell landing runs the chosen phases
  for real.
- Sealed by hand with `scripts/landing.py`'s `numstat_rows`,
  `render_inventory` and `sealed_diffstat`.
