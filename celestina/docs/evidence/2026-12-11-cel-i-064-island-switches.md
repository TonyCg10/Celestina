# Evidence: CEL-I-064, the Island's glyph switches and check capsules

- **Date:** 2026-12-11
- **Scope:** unit SC2 of `docs/superpowers/plans/2026-12-11-shell-controls-plan.md`: `celestina/src/island/{mod,page_sheets,menu,tray_card}.rs`, `island/pages/{mod,rows,network,bluetooth,notifications,...}.rs`, `sheet/{body,mod}.rs`, `island/tests/control_surface.rs`, `celestina/crates/celestina-app/src/controls/toggle.rs` (one signature)
- **Environment:** toolchain pinned by `celestina/rust-toolchain.toml`, `cargo -j 3 --locked`, session worktree `unit/celestina/CEL-I-064`, debug build, nested niri through `scripts/nest-run.sh` and `scripts/dev-session.sh --once` on the fake system bus (`examples/fake_system_bus`), never the live session
- **Artifact:** not applicable (no production build run in the worktree)
- **Approved preview:** `docs/superpowers/specs/2026-12-11-shell-controls-preview/index.html`, section 1, variant V2, approved by the author on 2026-12-11

## Procedure

```sh
cd celestina
cargo test -p celestina --locked -j 3
cargo test -p celestina-app --locked -j 3
cargo clippy -p celestina --all-targets --locked -j 3 -- -D warnings
cargo fmt --all -- --check
# nest: shell on the fake system bus, then `celestina island open PAGE` and
# `niri msg action screenshot-screen` from a probe inside the nest, at scale 1 and 1.5
cd .. && bash scripts/check-architecture-contract.sh
python3 scripts/session-checks.py celestina
```

## Result

- **Exit:** 0 for the commands above (see Observed for the two that ran last).
- **Observed:**
  - `celestina` lib: 3642 tests pass, 0 fail. `celestina-app` toggle tests pass.
  - Clippy and `fmt --check`: clean.
  - Wi-Fi, Bluetooth and Do-Not-Disturb rows lead with the moving glyph and have nothing at the end; airplane mode ends with the 44x28 check capsule. The row keeps `Plate::Row`, its key and its `Action`.
  - A pending row ("Aplicando…") keeps its glyph and capsule at full opacity; a held row (no action) dims the glyph and the capsule and takes no click or focus.
  - The Island, its page sheets and its menu ask for frames while a glyph moves, build the view once more at the frame it lands on, and stop asking after it.
  - Captures (nest, fake system bus): `2026-12-11-cel-i-064-island-switches/{network,notifications}-scale-{1,1.5}.png`.
  - Final review (Fable 5.2, high, round 1): six findings. Fixed: the landing frame was never built; the capsule's hover lagged or stuck because the views were not built when the highlight moved; the held Do-Not-Disturb menu row no longer fit with the bell (menu width 280 to 316, an empty 24 px icon box on the other rows so labels line up); the page sheet re-measured its content each frame while a glyph moved. Left (see Limits): hidden-page build while the Island is closed, "pending" read from the row's detail text. No second round was run: the fixes are small and have their own tests.

Canonical owner of the glyph and capsule: `celestina_app::controls::{icon_toggle_glyph, check_capsule_mark}`; the shell holds one `ControlSurface` beside each of its trees (capsule, page, page sheet body, menu). Old path removed from the Island's pages and menu: `view::switch` and the `Trailing::Switch` row. `view::switch`, `SWITCH_TRACK` and `SWITCH_KNOB` stay for `osd/` (unit SC3 removes them with the mute row). Dependency direction: `celestina` to `celestina-app` only through `controls` and `ControlSurface` (ADR 0016).

## Visible differences from the preview (section 1, column V2)

| Difference | Cause |
|---|---|
| No 10 % plate under the glyph; the row's wash is the pointer's mark | Plan decision 2: the row stays the one control; the glyph is display-only |
| No VPN row with a capsule | The Island's pages have no VPN switch row: a VPN is switched from a network card's buttons. The unit adds none |
| No detail line under Wi-Fi and Bluetooth ("Casa-5G", "2 dispositivos") | The fake system bus offers none; the pages draw what they are given |
| Different section labels and page chrome ("Red y avisos") | The preview is a composite; the shell's pages keep their own structure |
| Flat dark backdrop, no wallpaper glass | The nest has no wallpaper; HTML could not show compositor blur either |
| Menu: Do-Not-Disturb row leads with a bell; the other two rows lead with an empty 24 px box | Not in the preview; added so the labels line up. Menu is 36 px wider |

## Limits

- Hover, press and the glyph motion are not seen on screen: the captures are still frames at rest. Motion is covered by tests that read the built views.
- No click went through the Island in the nest; `a_click_on_the_row_toggles_as_before` checks the row's flags and `action_for`, not a real click.
- Text scale 1.3 was not captured. Row height, the capsule (44x28) and the glyph (20 in a 24 box) do not depend on it; the menu's held row was measured with Geist outside the shell (the reviewer's figures), not on screen.
- The bell's tilt, dim and strike delay are the named constants of unit SC1; the author decides if they become tokens.
- Open, bounded and not fixed: with the Island closed, a Do-Not-Disturb change builds the hidden Notifications page for the glyph's motion (at most about 460 ms of frames per change); a row is "pending" when its detail is the applying text, so a row held while pending shows its glyph undimmed until the answer arrives.
- No smoke phase ran. `session-checks.py` and the architecture contract are the gate; see Observed.

## Follow-up

- Unit SC3 removes `view::switch`, `SWITCH_TRACK` and `SWITCH_KNOB` with the level panel's mute row.
- Validation row `VAL-CEL-I-064` (the author, on screen): Wi-Fi, Bluetooth and Do-Not-Disturb glyph motion, airplane capsule, hover wash on the rows, the Island's menu width.

## Landing

- **Base revision:** `9c78065a8d4a7ab070f49dc8e7dbb018dea71f81`
- **Tier:** large (milestone, 3 zones: celestina/crates/celestina-app, celestina/src/island, celestina/src/sheet)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier large, full smoke, manifest source_fingerprint sha256:038419d4dc3d720ee4c88c236a20d52eda2e18ee4f9005523be490520f1e3087, verification_fingerprint sha256:4a845ec1efa117fce123c508dc41421319a1e307a50fba5ca7abe7a49a2f518a
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
