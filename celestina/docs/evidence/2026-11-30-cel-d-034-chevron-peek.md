# Evidence: the chevron peeks the app that arrived (CEL-D-034)

- **Date:** 2026-11-30
- **Scope:** `CEL-D-034`; `celestina/crates/celestina-ui`, `celestina/src/tray`, `celestina/src/island`, `celestina/src/pieces`, `celestina/src/app.rs`, `celestina/STATUS.md`, the ledger row and `VAL-CEL-D-034`
- **Environment:** worktree `celestina-CEL-D-034` on `2bdbd662`; Rust of `celestina/rust-toolchain.toml` and 1.100.0; private Cargo target `~/.cache/cel-d-034-tgt`
- **Artifact:** release `celestina` of the branch; not deployed (the landing builds and verifies)
- **Preview:** the tray notice preview, variant A without the persistent dot, approved by the author on 2026-11-30 (an artifact private to the author)

## What changed

- When an app listed in `bar.tray_hidden` registers its tray icon, the chevron shows that icon for 2.8 s on a lit box and goes back. No mark stays and no other piece moves. Apps that arrive together show one after another, 350 ms apart, at most four waiting.
- Nothing peeks for apps already there when the shell starts (10 s), for an app that left less than 10 s before, or on an output whose hidden-apps window is open.
- The toolkit's views can say a zoom, which runs on the open spring and is a single step under reduced motion.

## Procedure

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo +1.100.0 clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
bash scripts/check-architecture-contract.sh && bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
```

## Result

- **Tests:** 3611 passed, 0 failed, 2 ignored over the workspace. The new tests failed before the code they cover (the names they use did not exist). Both `clippy` runs and the three contracts pass.
- **Smoke:** the full smoke runs in the landing.
- **Review:** none. On 2026-11-30 the author asked to land directly, without the nest check and the review round the unit's plan listed.

## Limits

- The peek was never seen on screen: no nested compositor, no live session. Its look, its motion and its timing are proven only by tests of the view the bar is given; `VAL-CEL-D-034` is the first look.
- Steam, ZapZap and other real apps were not run; whether one of them registers again while running, outside the 10 s window, is not known.
- No second monitor, no AT-SPI.

## Follow-up

- The chevron's accessible name does not say which app peeks.

## Landing

- **Base revision:** `2bdbd6629446e9d7fde2d72d8d4894fd2762c643`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:307742c307d6cda2256a21494031ad609e79902234b3e68be5fdeeed1cd6dbfa, verification_fingerprint sha256:be5e824b2d2e7d6db3ddc55d71740d992e44a7cc35dda470b7d20637f6f31ea3
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
