# Evidence: register the greeter binary and the celestina-greetd crate (GRT-1-A)

- **Date:** 2026-12-02
- **Scope:** ordinary unit on sensitive paths (`docs/projects.toml`, `docs/standards/`); `GRT-1-A`:
  the registry lines of project `celestina`, the workspace member `celestina-greetd` with an
  empty crate, the greeter's paths in the sensitive-path list, the GRT-1 plan opened and closed
  here, and the root roadmap and status
- **Environment:** worktree `suite-GRT-1-A` on `b5219ec1`
- **Artifact:** not built here; `celestina/target/release/celestina-greeter` is produced by
  `CEL-I-020`'s landing, which follows this one

## Procedure

```sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
bash scripts/test-architecture-scanners.sh
python3 scripts/test-version-contract.py
python3 scripts/check-staged-units.py --root . docs/inventories/2026-12-02-greeter-registration/GRT-1-A.numstat.tsv
(cd celestina-rs && cargo fmt --all -- --check && cargo test -p celestina-greetd --locked)
```

## Result

- **Exit:** every command exits 0; `celestina-greetd` has no test yet (0 run). The staged-units
  check ran on the sealed index.
- **Review:** the registration commit was read in the greeter's final review (Opus 5.5,
  `/code-review` at high effort, round 1 of `CEL-I-020`, whose branch is stacked on this one):
  no finding.

## Limits

- Sealed by hand with `scripts/landing.py`'s `numstat_rows`, `render_inventory` and
  `sealed_diffstat`: a born-archived plan has no open row for `land-unit.py`. The commit reaches
  `main` by fast-forward with parent `b5219ec1`.
- Until `CEL-I-020` lands, a landing of the shell would stop at its artifact check
  (`missing production artifact: celestina/target/release/celestina-greeter`); the two land one
  after the other.

## Follow-up

None.
