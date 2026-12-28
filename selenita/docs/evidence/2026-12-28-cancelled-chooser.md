# Evidence: SEL-6-C — a cancelled chooser is not a failure

- **Date:** 2026-12-28
- **Scope:** light unit; `SEL-6-C`, `celestina-rs/crates/selenita-engine/src/record.rs`, `selenita/src/app.rs`, `selenita/src/record/mod.rs`
- **Environment:** worktree `selenita-SEL-CANCEL-1`
- **Artifact:** not applicable
- **Session checks runs:** 1

## Procedure

```sh
cargo test --manifest-path celestina-rs/Cargo.toml -p selenita-engine cancel
python3 scripts/session-checks.py selenita
```

## Result

- **Exit:** both 0; `a_cancelled_chooser_is_not_a_failure` covers the fix. About 25 counted lines.
- **Review:** one round by the session, no findings.
- **Class:** one-off.

The author reported on 2026-12-28 that closing Selenita's chooser opened Selenita with an error. The portal answers that with its cancel code; the recording worker reported every error as a failure, and a failure of a hidden launch shows the window. A cancel is now its own report, which only ends the launch.

## Limits

- No smoke and no live run: `VAL-SEL-CANCEL` in `selenita/VALIDATION.md`.

## Follow-up

None.

## Landing

- **Base revision:** `0ec48c02efeb8bfd9802480f9c04671e803e1e12`
- **Tier:** medium (maintenance, 31 lines, 2 zones: celestina-rs/crates/selenita-engine, selenita/src)
- **Check:** `production_artifact.py check selenita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check berilo --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** selenita build: build-production.sh exit 0, verify-production.sh exit 0, 43 s, manifest source_fingerprint sha256:f7ca5685dfa001356c0c0ff329be7ba43ebcbecf0cbea84ee0c6cc607eb164fb, verification_fingerprint sha256:fd32a15f844ead23174ec646a715863ccc3d2dd72647272070854897afbf4fab; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, crates celestina-rs: -p selenita-engine, 6 s, manifest source_fingerprint sha256:efb604ca1770054a79016902f46bbd044c3a1637e3737e8e89b55b9b9c660063, verification_fingerprint sha256:db349d26c81790f0627c529df8a0c44795a8882696c4a6810f4767dd01b7f905; berilo build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 46 s, manifest source_fingerprint sha256:9bab50d3f5f25f9b4f9a0b7b297d3d91cd25cd023e15d493103644c27e5c909a, verification_fingerprint sha256:a528bc32605504873bfe4941665f4bdabbe094d0a48100b890311f230d81d717
- **Deploy:** after the push: selenita: deploy-production.sh, status-production.sh; berilo: deploy-production.sh, status-production.sh
