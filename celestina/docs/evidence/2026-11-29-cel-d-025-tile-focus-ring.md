# Evidence: the focus ring around a window tile (CEL-D-025)

- **Date:** 2026-11-29
- **Scope:** light unit; `CEL-D-025`; `celestina-ui`, `src/sheet/mission.rs`
- **Environment:** `main` at `94c74693`; Rust 1.97.1; nested patched niri.
- **Artifact:** release `celestina` from `f27dd84e`, private target; not deployed.
- **Preview:** focus on tiles, variant A, approved by the author on 2026-11-29,
  <https://claude.ai/artifact/F3zT3vk8wQ3jaxV3zRzQBc> (private; source
  `cel-d/preview-pending/d022-ring/` in the sessions' notes).

## Procedure

```sh
cargo fmt --all -- --check && cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
timeout -k 60 2700 sh scripts/smoke.sh --binary <target>/release/celestina --only bar,osd,notify
bash scripts/check-architecture-contract.sh && bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
```

## Result

- **Exit:** all 0; 3292 tests passed, 2 ignored; `smoke: OK (only:
  notify,bar,osd)`; 75 changed lines outside documents.
- **Nest:** scale 1.5 and 1.0, two windows, virtual keyboard: the ring surrounds
  picture and caption, clear of the next tile and of the focused window's
  outline; Return focused the window.
  [1.5](2026-11-29-cel-d-025-tile-focus-ring/ring-1.5.jpg), [1.0](2026-11-29-cel-d-025-tile-focus-ring/ring-1.0.jpg).
- **Review:** one round; one finding fixed (a doc comment, the only source
  line changed after the nest and smoke), two pre-existing ones deferred.

## Limits

- Nest only; the real session is step 7 of `VAL-CEL-D-022`. Not run: wrapped or
  scrolled menu, scale 1.25, second output, reduced motion, AT-SPI.

## Follow-up

Existing before this unit: Tab does not scroll an overflowing mission control
to the focused tile; a tile sliding on a reflow can paint over the ring.

## Landing

- **Base revision:** `94c746936c029227b87b83f31c63350c3c985f1e`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:2574fd5da0db8f46a983502ceb79cf1851312d914e38cfd0f4b1285eec67dcc0, verification_fingerprint sha256:f469fae527d3d0d88cab1521c14374b34f491379883a72ea33f308ea3ea094c6
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
