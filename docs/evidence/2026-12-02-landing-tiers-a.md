# Evidence: count the shared Cargo workspace manifests by slice (DEV-4-A)

- **Date:** 2026-12-02
- **Scope:** ordinary unit on sensitive paths (`scripts/`); `DEV-4-A`: the
  workspace-manifest slice in `scripts/production_artifact.py`, its tests in
  `scripts/test-production-artifacts.py` and `scripts/test-land-unit.py`, the
  DEV-4 design and plan, the DEV-4 plan born archived here, the root roadmap
  and status
- **Environment:** worktree `suite-DEV-4-A` on `d7aac402`
- **Artifact:** not built here. `FINGERPRINT_SCHEMA` is now 2 and
  `scripts/production_artifact.py` is a verification input of every project,
  so every registered artifact is stale once and is built and verified again
  after this commit lands

## Before

The landing of `CEL-I-020` on 2026-12-02 took 31.5 minutes; about 24 of them
built and verified again `siderita`, `magnetita`, `grafita`, `fluorita`,
`hematita`, `cuprita`, `calcita` and `selenita`, because the unit added four
lines to `celestina-rs/Cargo.lock`. Every one of those apps builds with its
own `Cargo.lock` (measurements: the design's "Before" section).

## Procedure

```sh
python3 scripts/test-production-artifacts.py
python3 scripts/test-land-unit.py -k affected
sh scripts/test-production-artifacts.sh
sh scripts/test-land-unit.sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
sh scripts/check-documentation-contract.sh
python3 scripts/check-staged-units.py --root . docs/inventories/2026-12-02-landing-tiers/DEV-4-A.numstat.tsv
```

## Result

- **Exit:** every command exits 0. `test-production-artifacts.py`: 61
  tests, 11 new: a shared lock or `members` change keeps an app current; a
  `[workspace.dependencies]`, `[workspace.lints]` or `[workspace.package]`
  change, or unreadable TOML, makes it stale; a project that lists the
  manifests itself, has no exact and existing lock of its own, or has a
  manifest inside the shared workspace reads them whole; a TOML date in a
  sliced table hashes. `test-land-unit.py`: 127 tests, among them
  `affected_projects` leaving apps out of a shared lock change.
  `test_a_suite_unit_lands_through_the_real_guards_and_hooks` needs this
  unit's inventory to have its commit, so it ran green after the seal
- **Real registry:** for `celestina`, `siderita`, `grafita`, `fluorita`,
  `hematita`, `cuprita`, `calcita` and `selenita` both workspace manifests
  are sliced; `celestina-rs`, `magnetita` and `magnetita-android` list them
  among their own inputs and read them whole; `celestina-style` does not
  inherit them.
- **Review:** 2 rounds (Fable 5.2, high); fixed: `owns_lockfile` accepted a
  lock covered only by a parent directory or missing on disk (now exact,
  existing, and never for a manifest inside the shared workspace), and a TOML
  date in a sliced table raised; recorded as limits: the apps' own
  verifications reading the shared manifests whole, the schema bump's reach,
  `exclude`

## Limits

- The slice is for production inputs. An app's own verification that runs
  `cargo clippy` or `cargo test` on its core crates from `celestina-rs`
  reads the shared `Cargo.toml` and `Cargo.lock` whole, and is not repeated
  when only their unsliced parts change; `celestina-rs`'s own verification,
  which lists both among its inputs, runs clippy and those crates' tests
  under the new manifests.
- `FINGERPRINT_SCHEMA` changes the fingerprint of every registered project,
  not only the apps: `celestina-rs`, `celestina-style`, `magnetita` and
  `magnetita-android` are built and verified again once too.
- `cargo` reads the shared workspace's `exclude` when it resolves a
  member's workspace; an `exclude` change outside the slice that breaks
  an app's build would show only at that app's next landing.
- No production entry ran here (a session never runs them); the fixtures
  stand in. The first real effect is the next landing that changes only
  `celestina-rs/Cargo.lock` or `members`.
- Sealed by hand with `scripts/landing.py`'s `numstat_rows`,
  `render_inventory` and `sealed_diffstat`: a born-archived plan has no open
  row for `land-unit.py`. The commit reaches `main` by fast-forward with
  parent `d7aac402`.
