# Evidence: CEL-I-063, the control surface and the shell's dependency on `celestina-app`

- **Date:** 2026-12-11
- **Scope:** unit SC1 of `docs/superpowers/plans/2026-12-11-shell-controls-plan.md`: `celestina/crates/celestina-app/src/{surface,host,lib,glyph}.rs`, `controls/{toggle,field,mod}.rs`, `celestina/Cargo.toml`, `celestina/Cargo.lock`, `celestina/tests/dependency.rs`
- **Environment:** toolchain pinned by `celestina/rust-toolchain.toml`, `cargo -j 3 --locked`, session worktree `unit/celestina/CEL-I-063`, no GL, no nested compositor
- **Artifact:** not applicable (no deployable change: no call site in the shell yet)

## Procedure

```sh
cd celestina
cargo test -p celestina-app --locked -j 3
cargo clippy -p celestina-app --all-targets --locked -j 3 -- -D warnings
cargo build -p celestina --locked -j 3
cargo test -p celestina --locked --test dependency -j 3
cd .. && bash scripts/check-architecture-contract.sh
python3 scripts/session-checks.py celestina
```

## Result

- **Exit:** 0 for every command below.
- **Observed:**
  - `celestina-app`: 202 tests pass, 0 fail. `host/tests.rs` is unchanged.
  - Clippy on `celestina-app`: clean. `celestina` builds. `the_shell_depends_on_celestina_app` passes.
  - `check-architecture-contract.sh`: exit 0.
  - `session-checks.py celestina`: exit 0 (fmt, clippy of the workspace and tests of the workspace, 181 s); the check stamp is written.
  - Final review (Fable 5.2, high, round 1): no blocking finding; the host extraction is equivalent. Fixed after it: the smooth-curve control point is cleared by `Z`, the `outline` doc names `C S`, the dependency test reads depth 1, the ledger paths match the files touched.
  - Added with the unit: `ControlSurface`, `SurfaceLook`, `icon_toggle_glyph`, `check_capsule_mark`, `ToggleGlyph::Bell`, `secret_text_field_of`; the SVG path reader of `glyph.rs` now reads `c` and `s`.

Canonical owner of the slider and arrow-group input: `ControlSurface` in `surface.rs`. Equivalent recipes searched: `menu.rs` builds its own `ViewCx` with `Motions` by hand (left as it is; the plan does not list it). Old path removed: `slide_pointer`, `slide_key`, `group_key`, `Host.sliding` and `Look::build` are deleted from `host.rs`. Dependency direction: `celestina` to `celestina-app` (ADR 0016); `celestina-app` does not depend on `celestina`.

Visible change: none. The unit adds no call site, so no preview applies; the glyph motion of the bell follows the approved preview's `k-bell`.

## Limits

- No nested capture, no smoke and no live shell: the plan asks for none in SC1.
- The bell's tilt (10°), dim (0.5), strike delay (100 ms) and tilt time (300 ms) have no token; they are named constants that cite the preview, as `toggle.rs` does for the Wi-Fi and Bluetooth glyphs. The author decides whether they become tokens.
- `ControlSurface::build` takes the surface as holding the keyboard focus (`activated: true`); the window host passes its real value. The author confirms this default.
- `icon_toggle_glyph` takes no `enabled`: SC2 sets the disabled opacity on a held row's glyph itself. It also fixes its ink from text to the link accent, which suits rows; the bar's pieces in the preview never take the accent, so SC6 needs an ink parameter or a variant before it calls the function.
- `icon_toggle_glyph` reads hover and press from `lit_of` but a glyph alone shows no hover mark; whether it should is the author's call.
- The glyph's hover reaction and the bell's look are not seen on screen.

## Follow-up

SC2 to SC6 of the plan. `menu.rs` could build over `ControlSurface::build`.

## Landing

- **Base revision:** `6e37089fc5019d7ddfa69cdff5863c4200016ea3`
- **Tier:** medium (maintenance, 1465 lines, 3 zones: celestina/Cargo.lock, celestina/Cargo.toml, celestina/crates/celestina-app)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, full smoke, manifest source_fingerprint sha256:3a26d8feaacbdbbd10bb39b4388fc66e44014d9b96aa8283d7171f12cc15a919, verification_fingerprint sha256:4a845ec1efa117fce123c508dc41421319a1e307a50fba5ca7abe7a49a2f518a
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
