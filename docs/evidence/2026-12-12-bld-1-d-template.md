# Evidence: the application template and the crate size guard (BLD-1-D)

- **Date:** 2026-12-12
- **Scope:** unit `BLD-1-D` of [plan 2](../superpowers/plans/2026-12-12-suite-build-structure-plan-2.md) of the build structure design (ADR 0017): the section `## Rust applications` of `docs/standards/architecture.md`, one line in `cuprita/AGENTS.md`, `scripts/check-crate-size.py`, its tests and its baseline, and a call in `scripts/check-architecture-contract.sh`.
- **Environment:** worktree `suite-BLD-1-D`, stacked on `BLD-1-C` (`93e207f3`), then `BLD-1-E`, `BLD-1-B` and `BLD-1-A`; none has landed. Implementer: Sonnet 5.5, medium effort.
- **Artifact:** not applicable (no Rust and no production script changed).
- **Session checks runs:** 0. The unit changes no Rust and no `*-production.sh`; `session-checks.py` has no project for the suite's scripts, so the Python tests and the guards below are its checks.

## What changed

- `docs/standards/architecture.md`: `## Rust applications` (28 lines): binary crate and window, `<app>-core` in `celestina-rs`, a second view crate only past the cap, copy per crate, one integration test binary per new crate, test support as a crate, a new shell area as a crate under `celestina/crates/`, and the shared production target with aligned lockfiles. Cuprita's `AGENTS.md` says it follows the section.
- `scripts/check-crate-size.py`: `crate_sizes(root)` counts the tracked `*.rs` lines of every tracked package (`git ls-files`), nested packages apart, packages of halted projects left out. `main` refuses an unlisted crate over `CRATE_LINE_CAP = 20000`, a row whose crate is gone and a row whose crate is at or under the cap; growth of a listed crate is printed, never refused; `--update` rewrites existing rows only and refuses to run while a row is wrong.
- `scripts/crate-size-baseline.tsv`: three rows. `scripts/landing-tiers.toml` needed no change (`scripts/*-baseline.tsv` is already `uncounted` and `zoneless`).

## Procedure

Tests first on temporary git repositories (`scripts/test-crate-size.py`, 8 tests, red before the guard existed): 20,001 lines fails and 20,000 passes; a nested package is not counted in its parent; a listed crate that grew passes and prints `shell: 20000 -> 20708 (+708)`; a row for a crate now under the cap fails; a row for a crate that is gone fails; a halted project's crate is ignored; untracked and non-Rust files are not counted; `--update`. Then the baseline was generated with an empty file and the counts read from `crate_sizes`.

## Result

| Crate | Lines | Expected by the plan |
|---|---|---|
| `celestina` | 240,793 | about 240,000 |
| `celestina-rs/crates/grafita-core` | 82,640 | about 82,600 |
| `celestina-rs/crates/celestina-shell` | 29,171 | about 29,200 |

There is no other row and no unexpected one. The largest crates under the cap are `siderita` 19,305, `cuprita` 15,317, `magnetitad` 14,971 and `celestina-app` 14,651; `siderita` is 695 lines from the cap.

- `python3 scripts/test-crate-size.py`: 8 tests OK. `python3 scripts/check-crate-size.py`: exit 0, no growth line. `bash scripts/check-architecture-contract.sh`: OK. `bash scripts/check-documentation-contract.sh`: OK. `python3 scripts/check-language-contract.py`: OK. `python3 scripts/preflight_budget.py measure`: `celestina` 36,856, `cuprita` 27,133 (limit 40,960 each), `root-agents` 16,374 and `suite` 33,187, unchanged in kind.

## Review

Round 1 (Opus 5.5, high; read-only; no blocker). Three medium and five low findings; all eight were fixed in this unit, with tests (13 tests now):

- The architecture contract hid the growth line when the guard passed; it prints it now. A missing baseline file skipped the guard; now only a missing script does, and a missing baseline means no crate is listed. A failure message no longer claims a cause: "the crate size guard failed".
- A halted package nested in a live one added its lines to the parent; files under a halted project are skipped now.
- An invalid manifest or a malformed baseline row was silent or a traceback; both are errors that name the file or the line. A tracked file missing from the tree and a symlink are not counted.
- The template text said Cuprita follows it fully; it names the one exception (the `test-support` feature of `celestina-app`) until the toolkit's own project exists. "Which may only go down" now says the list of rows shrinks, not the sizes.
- `--update` keeps rows apart from problems, and says it wrote nothing when a row is wrong.

Round 2 was not run: the fixes are small and have tests. Defects found: 3 medium, 5 low. The reviewer did not run the architecture contract; this session did (OK).

## Limits

- The guard counts every line of tracked `*.rs` files, comments and blanks included, as the plan says.
- A crate that is not a workspace member is counted if its `Cargo.toml` is tracked and has a `[package]`; a package declared only through a path dependency outside the tree is not seen.
- The rule that a new shell area is born as a crate is for plans and reviews; no guard enforces it.

## Landing

- **Base revision:** `a9e53223c7ffe07587de740648a72aae72146092`
- **Tier:** critical (sensitive path cuprita/AGENTS.md)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-style --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check siderita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check magnetita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check magnetita-android --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check grafita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check fluorita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check hematita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: artifact digest or set does not match the recorded build; tests or rules changed; run verify-production.sh again; `production_artifact.py check calcita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check selenita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again
- **Build:** celestina verify: verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:8a9a05d6ed12871e8330729ad916465277976fd6bf716d52057fc28aae49a04f, verification_fingerprint sha256:f663030d472d946869b0128e5949147b60f6356418479571cd3e7cf6f50675d4; celestina-style verify: verify-production.sh exit 0, manifest source_fingerprint sha256:c651bca527620f1cc5f3900ca1c8732a7ced65aa903c049de33ee3d138159cc9, verification_fingerprint sha256:5cc29a1f6584bdd1775ebf37d3951bffd993f8e472e526955d3cd9dd2a58c23b; celestina-rs verify: verify-production.sh exit 0, manifest source_fingerprint sha256:d4e6c406464e01b028c69fa11dc7ccb3bc583ab3e436f9623c87ba3765c5215c, verification_fingerprint sha256:52edf8c3d30fbbfebb4ac1f20d27a9553867fabd333a603e8f51af83bf38cb96; siderita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:f8b8257a81e1c8ed3f4b30645d3e5c3d29443050b749ebe7bda5bb050eca758e, verification_fingerprint sha256:252188efc7444715231e30590dbf7ea9b70b3fbce1c20bc5e69a4667def1e973; magnetita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:882f603eee171e608a4b44864af448aa9706b24baaa0d8a83d70004f89d9ea6c, verification_fingerprint sha256:f432754134a1a450cf601b605a8b0dc3b59d1968a9a75e27d0ebcfbfd2fb5d17; magnetita-android verify: verify-production.sh exit 0, manifest source_fingerprint sha256:e6db750e9dd2f89ad99b4c418a597272cc0a44150a7f2f601d26f95be3765988, verification_fingerprint sha256:d9f0d70f9a0abdf7d64f00360f6d1edcda043e62eaf1ecc98eb1403fca89656f; grafita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:8bb79a6a4875142f6bff02c5e5763d1dca833eb24de35ccdd6440cc4a2cf3c18, verification_fingerprint sha256:d3594b1e0f783914ee78f6c971cf154de31e07f727209140eeb354eab1214286; fluorita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:4c28e39079716b5ba8acf809d48a2c47ad904a5843cf58b66c407f00426cc456, verification_fingerprint sha256:2bb9badc499edd82717c54e61897618066eb661a338ba3866849951ac0311441; hematita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:1f2d4a24beae860dd661a9143651dc2650d8c77d2130f00bd6fd782ca400b097, verification_fingerprint sha256:d9c85aefef5e538c1bd5d31510fec0756588720f2037cbf895bf62753e5ed8f5; cuprita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:a49cda9096d5fa5a2609a5ff6c2282bfc10e264ba4c9679f5a34a97c4fbc9729, verification_fingerprint sha256:74f483943d5e1c44e1b358a78d333e29c4ce1619957cf79d2078b0873a530853; calcita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:b6353501c48cfbe8380982c526d2911fa37480cd669d39fbea10d8720cd95664, verification_fingerprint sha256:525a72f6be78260447c598f9cef94f9eee21914855f02de0ccf7eb36d3adb437; selenita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:7cc2379a6efef1d338e48f3a80ed4d66a28baeaaa437c4a26987fcb68eef1663, verification_fingerprint sha256:26e0fa2090107dd16c3692b0c691fe355b8bfac6c8747f486938c1262b20c751
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; siderita: deploy-production.sh, status-production.sh; magnetita: deploy-production.sh, status-production.sh; grafita: deploy-production.sh, status-production.sh; fluorita: deploy-production.sh, status-production.sh; hematita: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh; calcita: deploy-production.sh, status-production.sh; selenita: deploy-production.sh, status-production.sh
