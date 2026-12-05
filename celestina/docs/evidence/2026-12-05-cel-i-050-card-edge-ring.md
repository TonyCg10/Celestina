# Evidence: CEL-I-050 — the card's edge and its ring

- **Date:** 2026-12-05
- **Scope:** light unit; `CEL-I-050`, bug: `celestina/src/polkit/state.rs` (the polkit and keyring card share its `paint`), `celestina/crates/celestina-paint/src/haze.rs`, tests in both
- **Environment:** worktree `celestina-CEL-I-050` on `306a8da4`; toolchain pinned by `celestina/rust-toolchain.toml`; the session's dev profile
- **Artifact:** not applicable in the session: the landing builds and verifies

The author saw steps along the keyring card's rounded edge and a focus ring that kept its size while the field shrank under a click.

The steps came from the blur region. The shell sends it as rectangles cut from the card's silhouette in 2 px bands, each band as wide as its widest point, so at the corners each band reached past the curve. Melibea blurs the whole region and clips it only to the layer's corner radius, so over the dim every band's corner showed as a step. `silhouette_slices_within` cuts 1 px bands, each as wide as its narrowest point and rounded inward, so no band leaves the card; the card's own fill covers the sub-pixel gap.

The ring was stroked on the field's resting rect. It now takes the field's press scale (`Tree::scale`) about the field's centre, as the tree paints the field, and scales its radius with it.

## Procedure

```sh
RUST_TEST_THREADS=3 cargo test -p celestina-paint --lib haze
RUST_TEST_THREADS=3 cargo test -p celestina --lib -- polkit keyring the_ring_shrinks
cargo clippy -p celestina -p celestina-paint --all-targets
python3 scripts/session-checks.py celestina
```

## Result

- **Exit:** all 0; `slices_within_never_leave_the_shape` checks every slice against the shape's distance field for several radii and sizes; `the_ring_shrinks_with_its_pressed_control_about_its_centre` pins the ring's rect under a 0.96 press
- **Review:** one round, the diff read in session (light unit)

## Limits

- Not looked at on screen; the author's check is `VAL-CEL-I-050`.
- The blur still ends in 1 px steps inside the curve, hidden by the card's fill. A blur clipped to a rounded subregion would need Melibea's help and is not part of this unit.

## Landing

- **Base revision:** `306a8da443c6f751afbd5b55ab6ae14ce7ae1079`
- **Tier:** critical (sensitive path celestina/src/polkit/state.rs)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:e08427aca7e6ac6154144c1c38075864ed63f885846bcc0c6d1adbf7fd55a28c, verification_fingerprint sha256:7deed5414b5120b8a09283803e933fe552d58a18d6f83e890884f64b2590522b
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
