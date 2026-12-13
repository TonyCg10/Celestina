# Evidence: Cuprita's artifact on the shell's target (BLD-1-C)

- **Date:** 2026-12-12
- **Scope:** unit `BLD-1-C` of [plan 2](../superpowers/plans/2026-12-12-suite-build-structure-plan-2.md) of the build structure design (ADR 0017): Cuprita's four production scripts, the registry entry of Cuprita, `scripts/build_trees.py` (`test_targets`), `scripts/check-lock-alignment.py`, `cuprita/Cargo.lock`, ADR 0017 and the design's status note.
- **Environment:** worktree `suite-BLD-1-C`, stacked on `BLD-1-E` (`04a4ca26`), which is stacked on `BLD-1-B` and `BLD-1-A`; none has landed. 8 cores, `jobs = 3`, `rustc 1.97.1`. Implementer: Sonnet 5.5, medium effort.
- **Artifact:** not applicable (a session may not run the production scripts).
- **Session checks runs:** 1 (`session-checks.py cuprita`, run 1, exit 0, before the review)

## What changed

- `cuprita/scripts/build-production.sh`, `verify-production.sh` (clippy and tests), `deploy-production.sh` and `status-production.sh` use `celestina/target` (tests in `celestina/target/tests`, with the dev profile flags of `BLD-1-E`). No `.cargo/config.toml` was added.
- `docs/projects.toml`: Cuprita's `artifact_paths = ["celestina/target/release/cuprita"]` and `test_target = "celestina/target/tests"`; its `artifact_manifest` stays under `cuprita/target`.
- Task 5 Step 1 (the gate): neither `production_artifact.py`, `project_registry.py` nor `build_trees.py` refuses an artifact under another project's build root. Only `test_targets` listed the shared test target twice; it lists each path once now (test `test_two_projects_may_share_one_target_and_one_test_target`, seen failing first).
- `scripts/check-lock-alignment.py` (+ `test-lock-alignment.py`, 7 tests) is called from `check-architecture-contract.sh` and described in `docs/standards/architecture.md`.
- `cuprita/Cargo.lock`: `image-webp` 0.2.5 to 0.2.4 (`cargo update --offline -p image-webp --precise 0.2.4`), the shell's version.
- `CupritaScriptText` in `scripts/test-production-artifacts.py` reads Cuprita's scripts and registry entry as text (the gap `BLD-1-E` noted).
- ADR 0017 amended and a status note added to the design with the four changes of plan 2.

## Procedure

Measurement (baseline Step 5, same commands, `<worktree>/target/m2*`, load under 3.2, nothing else compiling)

| Build | Baseline | Now |
|---|---|---|
| Shell release binary, cold | not a baseline row | 104.5 s |
| Cuprita, shell's target (warm) | 16.592 s | 16.5 s |
| Cuprita, own target (cold) | 66.647 s | 66.5 s |

The shared target is 4.0 times faster for Cuprita once the shell has built its release dependencies. In production the two builds share one target, so the 16.5 s is what a Cuprita landing pays after a shell landing built first; a Cuprita-only landing on a trimmed target pays the shell's dependencies once.

## Result

### Deviation from the plan

The plan expects the guard to report packages whose version sets differ. Run on the repository that also reports `winnow`: the shell's lock holds 0.7.15 and 1.0.4, Cuprita's only 1.0.4. That compiles once, and Cuprita cannot be made to hold 0.7.15. The guard reports a package only when Cuprita's lock holds a version the shell's lacks. The plan's test "one package at two versions in one lock and one in the other" became two tests: a subset passes, a version the base lacks is reported with both sets.

### Guards

- `python3 scripts/test-build-trees.py`: 36 tests OK. `python3 scripts/test-lock-alignment.py`: 7 OK. `python3 scripts/test-production-artifacts.py`: 71 OK. `bash scripts/check-architecture-contract.sh`: OK. `python3 scripts/check-lock-alignment.py`: exit 0 after the `image-webp` alignment (before it: one row). `cargo check --locked -p cuprita`: OK.

## Review

Round 1 (Opus 5.5, high; read-only; no blocker). Findings and what the unit did:

- **Medium: the shell's `cuprita` smoke phase builds on the registered path.** `celestina/scripts/smoke/cuprita.sh` builds with `CARGO_TARGET_DIR` set to the shell's target, so a release run writes `celestina/target/release/cuprita`. Before this unit that path was no artifact. With unchanged Cuprita inputs Cargo finds the binary fresh and touches nothing; with changed inputs the smoke leaves an unsealed new binary, the old seal fails its fingerprint, and `check --require-verified` refuses it (fails safe, never deploys wrong bytes). A Cuprita verification that runs at the same time as the shell's smoke aborts with "artifacts changed". Fixed: the script's comment said the build never touched the shell's target; it now says what happens. Not fixed: the overlap itself (a separate target for the smoke would cost the reuse this unit buys); the landing runs the two verifications one after the other.
- **Low: the lock guard blocks a shell landing.** A `cargo update` of `celestina/Cargo.lock` that leaves Cuprita with a version the shell no longer holds fails the architecture contract until `cuprita/Cargo.lock` is aligned. That is a performance cost turned into a hard error, as the plan says; there is no allowlist. A policy call for the author.
- **Low: the guard's rule** (a version only Cuprita holds) was judged correct. Not detected: the same version with other features, and git sources at another revision (none today).
- **Low: the old `cuprita/target/release` stays.** The prune only removes `debug` profiles, so Cuprita's old release directory is never deleted. Command for the author, after this unit has landed and a Cuprita landing has built on the shared target:

  ```sh
  rm -rf /home/toni/CODIGO/CELESTINA/cuprita/target/release
  ```

  It deletes only Cuprita's old release build files (the installed binary under `~/.local/bin` stays); `cuprita/target/production-artifact.toml` stays.
- **Low: a halted shell with a live Cuprita** would put `celestina/target` among the prune's build roots. Hypothetical today.
- **Info:** `image-webp` 0.2.5 to 0.2.4 is the shell's own version in production. Whether 0.2.5 fixes something security-relevant was not checked (no network).

Round 2 was not run: the fixes are a script comment and this text. Defects found: 1 medium, 4 low. Reviewer not run on the fixes.

## Limits

- No production script ran: the first real landing is the first run of the edited Cuprita scripts on the shared target.
- Whether the smoke's `nest` run sees the binary fresh (an environment variable Cargo tracks may differ) was not checked.
- Whether building Cuprita on the shell's target invalidates fingerprints of shared crates the shell's sealed artifacts need was not measured.
- Two Cargo builds of different workspaces in one target serialize on Cargo's lock; not measured.
- A Cuprita-only landing right after the post-landing prune of the shell's target was not measured.

## Landing

- **Base revision:** `9dd92b0e637dddb8c53266b78b3216676322d879`
- **Tier:** critical (sensitive path celestina/scripts/smoke/cuprita.sh)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: artifact is not verified yet; run verify-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-style --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check siderita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check magnetita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check magnetita-android --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check grafita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check fluorita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check hematita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; artifact digest or set does not match the recorded build; tests or rules changed; run verify-production.sh again; `production_artifact.py check calcita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check selenita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again
- **Build:** celestina verify: verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:8a9a05d6ed12871e8330729ad916465277976fd6bf716d52057fc28aae49a04f, verification_fingerprint sha256:a6265bd5fa0043703c88d9e41113552d3dac1adfd3c5af411405c9f15ae5ef43; celestina-style verify: verify-production.sh exit 0, manifest source_fingerprint sha256:c651bca527620f1cc5f3900ca1c8732a7ced65aa903c049de33ee3d138159cc9, verification_fingerprint sha256:f528305eb3f95a7b07663bf24ea159c3a72e702c927a007439711eb425a5e5b8; celestina-rs verify: verify-production.sh exit 0, manifest source_fingerprint sha256:d4e6c406464e01b028c69fa11dc7ccb3bc583ab3e436f9623c87ba3765c5215c, verification_fingerprint sha256:92bdf777fecb1f1d1484df2c9234430313ece9707375651ec1ca94d9a0bf871c; siderita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:f8b8257a81e1c8ed3f4b30645d3e5c3d29443050b749ebe7bda5bb050eca758e, verification_fingerprint sha256:946dae4d2304eacfa4cf63161b41920972f1b12da6c4335ff374e2b9e2f0a61d; magnetita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:882f603eee171e608a4b44864af448aa9706b24baaa0d8a83d70004f89d9ea6c, verification_fingerprint sha256:c6f75d7c0e4a1ec25c5916c3afb3af5e5dfca994f0ff7d4c1c2b5bd02dd3cd57; magnetita-android verify: verify-production.sh exit 0, manifest source_fingerprint sha256:e6db750e9dd2f89ad99b4c418a597272cc0a44150a7f2f601d26f95be3765988, verification_fingerprint sha256:60491d9c9d5836598cd2624886a2c9567e1329b5fab2160cd0f0267172fa8288; grafita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:8bb79a6a4875142f6bff02c5e5763d1dca833eb24de35ccdd6440cc4a2cf3c18, verification_fingerprint sha256:a36eb1f161b1c1703fcf49426c98570ee7926a89266d70fc25497bef9dc3d177; fluorita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:4c28e39079716b5ba8acf809d48a2c47ad904a5843cf58b66c407f00426cc456, verification_fingerprint sha256:adf9a9993543068b9434ba4cf7c8bf8507ed882a2d60f78fc5a319443e38ddbf; hematita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:1f2d4a24beae860dd661a9143651dc2650d8c77d2130f00bd6fd782ca400b097, verification_fingerprint sha256:6fa6ebe9ee49247306f911b18e855e439d4342f923fd343af08c3667f39a57cd; cuprita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:a49cda9096d5fa5a2609a5ff6c2282bfc10e264ba4c9679f5a34a97c4fbc9729, verification_fingerprint sha256:b513c56eb2e605e63b0a4492d72f30cffe13f1bb8043491d1c196660bcbd0850; calcita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:b6353501c48cfbe8380982c526d2911fa37480cd669d39fbea10d8720cd95664, verification_fingerprint sha256:6fdf6d835fd742e690c950eb8895751133d48b67174aad4219bb26f9ddc0d110; selenita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:7cc2379a6efef1d338e48f3a80ed4d66a28baeaaa437c4a26987fcb68eef1663, verification_fingerprint sha256:8f47755720ce6632e0462ed0349ae8f916131a61ac850de395932c3b1d5b27d8
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; siderita: deploy-production.sh, status-production.sh; magnetita: deploy-production.sh, status-production.sh; grafita: deploy-production.sh, status-production.sh; fluorita: deploy-production.sh, status-production.sh; hematita: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh; calcita: deploy-production.sh, status-production.sh; selenita: deploy-production.sh, status-production.sh
