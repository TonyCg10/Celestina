# Evidence: let a small unit skip clippy and the tests its session passed (DEV-4-D)

- **Date:** 2026-12-03
- **Scope:** ordinary unit on sensitive paths (`scripts/`,
  `celestina/scripts/`, `docs/projects.toml`, `docs/standards/`,
  `docs/contracts/`, an `AGENTS.md`, `.github/`); `DEV-4-D`:
  `scripts/session-checks.py`, the `stamp` subcommand and `stamp_digest` of
  `scripts/production_artifact.py`, the small tier's stamp branch in
  `celestina/scripts/verify-production.sh`, `celestina/clippy.toml` as a
  verification input of the shell, their tests and CI wiring, the norms, the
  shell's `AGENTS.md`, the DEV-4-D plan opened and closed here, the root
  roadmap and status
- **Environment:** worktree `suite-DEV-4-D` on `92447912` (DEV-4-C landed as `c9863f30`)
- **Artifact:** not built here; `docs/projects.toml` gains a verification
  input of the shell and the verify script changes, so the shell is verified
  again after this commit

## Procedure

```sh
python3 scripts/test-production-artifacts.py
python3 scripts/test-session-checks.py
python3 scripts/test-land-unit.py -k stamp
python3 scripts/test-land-unit.py -k tier
python3 scripts/test-land-unit.py -k scope
sh scripts/test-land-unit.sh
sh scripts/test-production-artifacts.sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
sh scripts/check-documentation-contract.sh
sh -n celestina/scripts/verify-production.sh
python3 scripts/session-checks.py celestina   # once, before the review fixes
python3 scripts/check-staged-units.py --root . docs/inventories/2026-12-02-landing-tiers-d/DEV-4-D.numstat.tsv
```

## Result

- **Exit:** every command exits 0. `test-production-artifacts.py`: 67 tests,
  among them the digest ignoring only the shell's own version in
  `celestina/Cargo.toml` and its lock entry and changing with every other
  byte, the tool scripts and `clippy.toml`. `test-session-checks.py`: 12
  tests: a stamp only after every command passed and the inputs held still,
  none on a failure, a moved input, a linked `target/` or outside a session
  worktree or in the canonical checkout, old stamps pruned, fixture commands
  only with a fixture store, the private target and the dropped variables.
  `test-land-unit.py`: 182 tests, among them a small tier with a stamp
  skipping lint, without one running it, and a medium tier ignoring it.
  `test_a_suite_unit_lands_through_the_real_guards_and_hooks` needs this
  unit's inventory committed, so it ran green after the seal.
- **Real run:** `session-checks.py celestina` in this worktree, before the
  review moved the checks to a private target: fmt 1.8 s, clippy 18.5 s,
  tests 98.8 s, 119 s in all, on the shared warm target; `stamp celestina`
  found the stamp; the stamp was deleted afterwards. The first run on the
  private target builds cold and was not timed.
- **Review:** 2 rounds (Fable 5.2, high), then the session's own fix. Round
  1: the shared session target let the checks reuse crates another worktree
  built (Cargo judges freshness by file times), now a private target per
  worktree; `celestina/clippy.toml` was in no fingerprint, now a
  verification input; the checking scripts were not in the digest, now
  hashed; the norms named the background verification as existing. Round 2:
  environment variables that change the compiler, runner, profile, target or
  clippy configuration still reached the checks; the session dropped them by
  prefix, refused a linked `target/`, and named the worktree's
  `.cargo/config.toml` as a limit.

## Limits

- The limits the standard names: dev profile against release, tests that
  skip without a host tool, an edit made and undone during the run, the
  worktree's `.cargo/config.toml`, and the stamp as a local file anyone with
  the state directory can write.
- The real `verify-production.sh` did not run here; fixtures stand in.
- Sealed by hand with `scripts/landing.py`'s `numstat_rows`,
  `render_inventory` and `sealed_diffstat`.
