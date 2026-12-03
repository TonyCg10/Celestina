# Evidence: pick the landing's tier from the unit's diff (DEV-4-B)

- **Date:** 2026-12-03
- **Scope:** ordinary unit on sensitive paths (`scripts/`,
  `celestina/scripts/`, `docs/standards/`, `docs/contracts/`, an
  `AGENTS.md`); `DEV-4-B`: the tier classifier in `scripts/landing.py` and
  its lists in `scripts/landing-tiers.toml`, `--tier` and the tier's
  passage through `scripts/land-unit.py`, `CELESTINA_VERIFY_TIER` and
  `verify-scope` in `celestina/scripts/verify-production.sh`, their tests in
  `scripts/test-land-unit.py`, the "Landing tiers" section of the
  verification standard, the landing contract, the shell's `AGENTS.md` and
  `README.md`, the DEV-4-B plan opened and closed here, the root roadmap and
  status
- **Environment:** worktree `suite-DEV-4-B` on `58e60316` (DEV-4-A landed as `f7b1c7c9`)
- **Artifact:** not built here; the shell's verify script and the landing
  scripts are verification inputs of every project, so the landing after
  this one verifies them again

## Procedure

```sh
python3 scripts/test-land-unit.py -k "tier or smoke or scope"
sh scripts/test-land-unit.sh
sh scripts/test-production-artifacts.sh
sh -n celestina/scripts/verify-production.sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
sh scripts/check-documentation-contract.sh
python3 scripts/check-staged-units.py --root . docs/inventories/2026-12-02-landing-tiers-b/DEV-4-B.numstat.tsv
```

## Result

- **Exit:** every command exits 0. `test-land-unit.py`: 162 tests, 35 new
  or changed for the tier: the order of the rules (critical, documents,
  small, large, medium), the glob matcher, zones, lines without documents,
  lockfiles or baselines, a version-bumping kind never documents, paths main
  brought or a squashed dependency left out, `--tier` raising and a lower one
  refused at `preflight`, the tier kept across `--continue`, the documents
  tier running no entry, a small tier with no smoke, `--smoke` adding phases,
  `verify-scope` read and covering by tier (an unreadable file covers
  nothing, critical needs a recorded critical verification), and the
  sensitive list equal to the standard's.
  `test_a_suite_unit_lands_through_the_real_guards_and_hooks` needs this
  unit's inventory committed, so it ran green after the seal
- **Review:** 2 rounds (Fable 5.2, high). Fixed: a docs-only unit landed
  with a versioned kind took the documents tier although the landing bumps
  its version (now at least small); a stacked branch whose dependency landed
  squashed was classified by the dependency's paths (paths whose bytes equal
  `origin/main`'s are left out); a large verification covered a critical
  landing (critical now needs a recorded `tier=critical`); a lockfile change
  could land small without a smoke (`not_small`); `--smoke` was silently
  dropped under the documents tier (now a printed line); four wording slips
  in the norms. Recorded, not changed: `LAND_UNIT_TIERS` replaces the lists
  in the real tool as `LAND_UNIT_SMOKE_PHASES` does; a module that changes
  shape (`x.rs` to `x/`) reads as a new zone, which only raises the tier

## Limits

- The shell's real `verify-production.sh` did not run here (a session never
  runs the production entries); the landing fixtures run doubles that write
  `verify-scope` as it does, and the script got `sh -n`. Its first real run is
  the next shell landing.
- Medium and large tiers run the full smoke until `DEV-4-C` maps paths to
  phases, and a small tier still runs clippy and the tests until `DEV-4-D`'s
  stamp. A small shell unit already skips the smoke and
  `test-production-artifacts.sh`.
- A partially verified artifact is recorded `verified` in its manifest; only
  `land-unit.py` reads `verify-scope` (the standard states it). `DEV-4-E`
  adds the full verification of `main` that covers what a cheaper tier
  skipped; until then the next landing whose tier needs more verifies again.
- Sealed by hand with `scripts/landing.py`'s `numstat_rows`,
  `render_inventory` and `sealed_diffstat`: a born-archived plan has no open
  row for `land-unit.py`.
