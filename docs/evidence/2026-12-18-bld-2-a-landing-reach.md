# BLD-2-A: a landing verifies only what the unit reaches

- **Date:** 2026-12-18
- **Scope:** small unit on sensitive paths (`maintenance`; the landing tool, the artifact tool, every verify entry and the registry)
- **Environment:** worktree `suite-BLD-2-A` on `5b5f67bb`
- **Artifact:** every project's verification fingerprint changes once (its input list); no production input changes
- **Reason:** the author asked for it on 2026-12-18. Of the 124 landings with a `Landing` section since
  2026-12-01, 9 verified 11 or 12 projects (25 to 30 minutes each, DEV-4) and 19 more verified 3 to 10,
  mostly with no change of their own.
- **Model and effort:** Fable 5.2; review rounds in Result.

## What changed

| Before | Now |
|---|---|
| the architecture guard, its scanners and baseline, the artifact tool and its tests are verification inputs of all 12 projects | no project's input; `pre_guards` runs them once |
| every verify entry runs the artifact tool's tests (22 s) and the architecture guard (4 s) | no entry does |
| a shared crate or script change rebuilds the Qt applications | `siderita`, `fluorita` and `calcita` are `frozen`: built only for their own roots |
| a consumer of a changed crate runs fmt, clippy and all its tests | it runs its window's tests only (`CELESTINA_VERIFY_DEPENDENT`) |
| the shell and `celestina-rs` lint and test their whole workspace | the changed crates and their dependents (`scripts/affected-crates.py`) |

- `grafita` is not frozen: GRA-RUST is replacing its Qt build now.
- The `Frozen projects` rule is in `docs/contracts/landing.md`: the root `AGENTS.md` had 31 bytes left of
  its preflight budget.
- `scripts/production_artifact.py` joins `STAMP_SCRIPTS`, so a check stamp still names the tool that
  computed its digests.
- The shell's entry keeps the literal `test --workspace --locked)` branch: `tests/lock_scripts.rs` and
  `tests/greeter_scripts.rs` read it, and editing a `lock_*.rs` guard is a security path.
- `scripts/session-checks.py` still checks the whole workspace.

## Procedure

```sh
python3 scripts/test-land-unit.py
sh scripts/test-production-artifacts.sh
python3 scripts/test-affected-crates.py
python3 scripts/test-session-checks.py
python3 scripts/test-preflight-budget.py
bash scripts/test-architecture-scanners.sh
python3 scripts/test-version-contract.py
sh scripts/test-followup-verify.sh
bash scripts/test-production-common.sh
python3 scripts/test-land-text.py
bash scripts/test-commit-scope.sh
python3 scripts/production_artifact.py check-inputs
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
sh scripts/check-documentation-contract.sh
```

## Result

- **Exit:** every command exit 0. `test-land-unit.py` 200 tests, `test-production-artifacts.py` 71,
  `test-affected-crates.py` 6 (new).
- **Review:** one round, Opus 5.5 subagent at its default effort (read by hand; a subagent cannot run
  `/code-review`); 2 important and 10 minor findings, below. The fixes were checked by the session's tests,
  with no second reviewer.
- **Selection on the real workspaces** (`affected-crates.py`, by hand): `celestina/src/main.rs` gives
  `-p celestina`; `celestina/crates/celestina-video/src/lib.rs` gives `-p celestina-video`;
  `celestina/crates/celestina-ui/src/lib.rs` gives 6 of the 12 members; `celestina/Cargo.lock` and
  `celestina-style/tokens.toml` give `--workspace`; `celestina-rs/crates/cuprita-core/src/lib.rs` gives
  `-p cuprita-core` in `celestina-rs`.
- **Session checks:** not run; no Rust change. No smoke (no security path changes).

## Limits

- No Rust command ran with a narrowed selection in the session: the first later landing does.
- This unit's own landing runs the old tool, so it verifies all 12 projects once, whole.
- A dependent project that a changed dependency makes fail clippy (a new `must_use`, a deprecation) passes
  its landing and fails at the project's next own change.
- `-p` resolves features for the selected crates only, where `--workspace` unified them over the
  workspace; the session's own `cargo test -p` runs are the precedent.
- A frozen application keeps the shared code of its last build; nothing says so in its window.
- Time saved is not measured; the next landings' durations are the measure.

## Review

| Finding | Fix |
|---|---|
| important: a narrowed shell selection skipped source guards that read crates they do not depend on (`celestina-wayland/tests/lock_profile.rs`, `celestina-lock-verify/tests/source_guards.rs`) | `affected-crates.py --always`; the shell's entry names both crates |
| important: the artifact tool's tests no longer ran for a changed project entry or `celestina/clippy.toml`, which they read | `pre_guards` runs them for those paths too |
| an example or bench under a project's roots is no input, so an owner landing narrowed past it | the list holds every changed path under `commit_roots` |
| the evidence said "no formatting or lint" for entries that ignore the variable | reworded |
| `frozen` took any value | a date string, or the landing stops |
| `affected-crates.py` compared unresolved paths | both sides resolved |
| the follow-up did not clear the two variables | cleared |
| stale sentences in `verification.md`, the shell's entry and the contract | corrected |

## Follow-up

- `verify-scope` records a narrowed or dependent run as `lint=ran`.
- No test pins a selection on the real workspaces (it needs `cargo metadata`).
- `agent-context.py` does not announce a frozen project.
- The Rust Grafita's verify entry, when the switch registers it, takes the dependent form of
  `cuprita/scripts/verify-production.sh`.

## Landing

- **Base revision:** `5b5f67bbf736d1d19d68b40becc5bebaa2637281`
- **Tier:** critical (sensitive path .github/workflows/contracts.yml)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-style --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: artifact is not verified yet; run verify-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check siderita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check magnetita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check magnetita-android --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check grafita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check fluorita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check hematita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again; `production_artifact.py check calcita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check selenita --require-verified` exit 1: production-artifact: tests or rules changed; run verify-production.sh again
- **Build:** celestina verify: verify-production.sh exit 0, tier critical, no smoke, manifest source_fingerprint sha256:fa1ebbd5bde2f67176bf25fe142b274918b45e837d1edc55e58b1aec900cfdac, verification_fingerprint sha256:05d085d590f609f0e5927e34f6dfce8cec30d073df6e292886a8c422c3c0e823; celestina-style verify: verify-production.sh exit 0, manifest source_fingerprint sha256:016173a21d5e8532105131ed8b431f0871ade10a7b6592a59ab5f54bb0ed6805, verification_fingerprint sha256:dacec47e3cf3065db62321d920f7e9cc4f6a58e01336dda1fbceb386c63710ea; celestina-rs verify: verify-production.sh exit 0, manifest source_fingerprint sha256:0f2ccdf4d7c1aae5cdf20b5c7c9d87e15249b53ea8631d57251751f7a3e567a4, verification_fingerprint sha256:12df1d3c7bb934f5789887a65ccdfcf967ef9d13aa7fa559b70b15eb5d46cd0f; siderita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:1590e5c54e60a1e8c58376fbf1a928ed4729aa8619e9e901e25a965e58aad2c9, verification_fingerprint sha256:e8b6a5b882fd3d6493e3c3be2b3e68c166cd7ec7e50239dc92fa74ef0729d9bb; magnetita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:e986c6a2166022edea4d307e1ca43b86c5cd732627fe12691a195e2690e09a17, verification_fingerprint sha256:fd33d37e3f3ab07d4bb2d8e62136bc122696f7c3696e593aa812a98f97ccbc26; magnetita-android verify: verify-production.sh exit 0, manifest source_fingerprint sha256:c5c2473c77b0e9f1ec1d2895850e6e8da0f6b40052e48a3596cfbfb4c91058aa, verification_fingerprint sha256:fd257d3e4fe8e73ce58a5315fc698e5dcf005f27cfe4bdb485167a5d6176ef00; grafita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:6ab36c0a03003bd723c4913cfcf336a15868552a73d81a9c72069d81fe711015, verification_fingerprint sha256:9a93815b82ceee6d12a1e301c002803823cade73524ea10095efab4d62fde774; fluorita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:bc525b3dd0527c5094164fbea663271bce3e27886b9a6bc89d6e5c01557c3d1c, verification_fingerprint sha256:544a85e8dd329c1353aadee8c0a4619920986b1003c38d057f56e37105b9373a; hematita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:3baaad0b367c9e7bcd42f8a3acc518a0014dce66ad50d9717998d8bbec8fa0b0, verification_fingerprint sha256:33fcdf3f283624c2fe8c0ad22339036877715f41e13a40855ba11bc1b1b08551; cuprita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:672c3450ab9dfccd9ce44a4ee3e7a7a1ad83c95c8d621d3df2534a3b45fa2409, verification_fingerprint sha256:4acebff7b4ac4739f1699a6dc5be61b798cc30160228060d223554b4b2ebe8f2; calcita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:d0f687b0b659e57f2882b5ff248ee25015c497c14cb479062168ed69686caa11, verification_fingerprint sha256:0c8c0b322fd7ecfb068f00b103a0d305f80ed68430dd2b97aa03a661d8964302; selenita verify: verify-production.sh exit 0, manifest source_fingerprint sha256:32a4c353ca6d9f5400a9e1417b20509ec2db3686033b4201f50abd738c29af4e, verification_fingerprint sha256:9de84bcccb6c65fa315ccc5b831f5f74a0c9df44dd0155f02f38a72081ebeb67
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; siderita: deploy-production.sh, status-production.sh; magnetita: deploy-production.sh, status-production.sh; grafita: deploy-production.sh, status-production.sh; fluorita: deploy-production.sh, status-production.sh; hematita: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh; calcita: deploy-production.sh, status-production.sh; selenita: deploy-production.sh, status-production.sh
