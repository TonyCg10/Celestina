# Evidence: the keymap capsule (CEL-D-037)

- **Date:** 2026-11-30
- **Scope:** `celestina:` unit `CEL-D-037`, a `bug`; `src/keymap/view.rs` and
  `surface.rs`, off the sensitive paths.
- **Environment:** worktree `celestina-CEL-D-037`, from `origin/main` `5f03bc88`.
- **Artifact:** not built here: the landing builds it.

On 2026-11-30 the author saw the dot of `CEL-D-033` live and found it amateur,
then chose variant B of the second preview:
<https://claude.ai/artifact/Gb5ZvxEJcbjaLkys2i4Eer>.

## Procedure

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

## Result

- **Exit:** all three 0; 3699 tests passed, 0 failed, 2 ignored.
- **Observed:** the mark is a 44 by 24 capsule, 12 from both edges, with the
  glass, a hairline, a small shadow and an 18 by 6 accent pill. It asks for blur
  once fully grown. The corner square is 56, so that it holds the capsule. The
  card, the appear and leave motion and the timings are unchanged.
- **Review:** none. The author asked on 2026-11-30 for the change without
  further steps, to check it live.

## Limits

- Nothing was seen on screen: no nested session and no capture before the
  landing, whose smoke checks the surface's life and not its look.
- The design of `CEL-D-033` still describes the dot and the 48 square; this
  record replaces those two points.

## Follow-up

`VAL-CEL-D-037`.

## Landing

- **Base revision:** `5f03bc8844035d325b8c29ad8af22b82e181a0a0`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:9d07f2d3955ef2c48d01ba429ed1f71cb2fab5d3f4dac84e8dad850608c270ee, verification_fingerprint sha256:7203bf127fccde6bb84656b5fa9f91c2db6b02de195f49c366bca4c9665b7792
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
