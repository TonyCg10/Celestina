# Evidence: menus follow the keyboard focus (CEL-D-026)

- **Date:** 2026-11-29
- **Scope:** light unit; `CEL-D-026`; `src/sheet/mod.rs`, `src/island/tests`
- **Environment:** `main` at `b1900a22`; Rust 1.97.1; nested patched niri.
- **Artifact:** release `celestina` from `3ea79d16`, private target; not deployed.
- **Preview:** none: no look changes. A menu taller than its window scrolls to
  the focused node, as the author asked on 2026-11-29.

## Procedure

```sh
cargo fmt --all -- --check && cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
timeout -k 60 2700 sh scripts/smoke.sh --binary <target>/release/celestina --only bar,osd,notify
bash scripts/check-architecture-contract.sh && bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
```

## Result

- **Exit:** all 0; 3294 tests passed, 2 ignored; `smoke: OK (only:
  notify,bar,osd)`; 127 changed lines outside documents. The new test failed
  before the fix (`Tab to 301`).
- **Nest:** scale 1.5, 22 windows on three workspaces, virtual keyboard: the
  menu scrolled to each tile, down to the last, went back to the top with the
  subtitle on wrapping, followed Shift+Tab to the end, and Return focused that
  window. [Tab 12, Tab 22, wrap](2026-11-29-cel-d-026-menu-focus-scroll/follow-1.5.jpg).
- **Review:** one round; no defect found; the findings below deferred.

## Limits

- Nest only; the real session is step 6 of `VAL-CEL-D-022`. Only mission control
  scrolled in the nest. Not run: scale 1.0, second output, reduced motion, AT-SPI.

## Follow-up

A tray menu whose surface shrinks while open would scroll twice (unconfirmed).
Hover stays on the node scrolled away until the pointer moves, as with the
wheel. Focus moved by a page action is not scrolled to (existing).

## Landing

- **Base revision:** `b1900a2236e872eb5aa804fe607b284e150ef8d3`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:41dcae609f781cf6dc03e83dff9b7b4998e4b7d9cd34c0a25d56530e119904d0, verification_fingerprint sha256:f469fae527d3d0d88cab1521c14374b34f491379883a72ea33f308ea3ea094c6
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
