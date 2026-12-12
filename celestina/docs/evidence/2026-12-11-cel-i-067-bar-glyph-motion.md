# Evidence: CEL-I-067, glyph motion in the bar's pieces

- **Date:** 2026-12-11
- **Scope:** unit SC6 of `docs/superpowers/plans/2026-12-11-shell-controls-plan.md`: `celestina/crates/celestina-app/src/controls/toggle.rs` (`ToggleGlyph::Speaker`, `ToggleGlyph::Microphone`, `icon_toggle_glyph_in`), `celestina/src/pieces/{volume,level,network,bluetooth,notifications,conn_glyph,brightness,mod}.rs`, `celestina/src/island/bar_tree.rs`
- **Environment:** toolchain pinned by `celestina/rust-toolchain.toml`, `cargo -j 3 --locked`, session worktree `unit/celestina/CEL-I-067`, debug build, nested niri through `scripts/dev-session.sh --once --own-bus --scale 1` on the fake system bus of `examples/fake_system_bus`, never the live session
- **Artifact:** not applicable (no production build run in the worktree)
- **Approved preview:** `docs/superpowers/specs/2026-12-11-shell-controls-preview/index.html`, section 4 (column `Nuevo`) and section 6, approved by the author on 2026-12-11

## Procedure

```sh
cd celestina
cargo test -p celestina-app --locked -j 3 toggle
cargo test -p celestina --locked -j 3 --lib
cargo clippy -p celestina -p celestina-app --all-targets --locked -j 3 -- -D warnings
cargo fmt --all -- --check
# nest: the bar's end holds network, Bluetooth, battery and power-profile; the
# fake BlueZ adapter is powered off and on with busctl while the probe takes
# `niri msg action screenshot-screen` every 40 ms, cropped to the piece
# (probe in the evidence folder)
cd .. && bash scripts/check-architecture-contract.sh
python3 scripts/session-checks.py celestina
```

## Result

- **Exit:** 0 for `bash scripts/check-architecture-contract.sh` and for `python3 scripts/session-checks.py celestina` (fmt, clippy and tests of the whole workspace, stamp written). The nest run ended with its probe's status 0.
- **Observed:**
  - The tests of the speaker and the microphone pin the preview's values: waves fade 180 ms and fold 5 grid units left over 300 ms (near wave waits 70 ms muting, far wave 80 ms unmuting), the cross draws over 220 ms (second stroke after 100 ms), the microphone dims to 50 % over 200 ms and its slash draws over 300 ms.
  - `icon_toggle_glyph` (the Island's switches, SC2) keeps its look and motion: the same parts, alphas and widths at 50, 100, 210 and 510 ms, and its ink mixes `TextHi` toward `AccentLink` as before. `icon_toggle_glyph_in` draws the same parts in one fixed ink and glides no colour.
  - A piece glyph changes with motion and the bar's `is_animating` ends after it; a frame that comes after the move has ended lands the glyph it finds in flight; under reduced motion the change is at once. Battery, brightness and power profile still draw plain icons and start no frame.
  - A piece keeps its node key, plate, `interactive`/`focusable`, the 18 px glyph box and its text; the events, `Action`s and input are untouched.
  - Capture: `2026-12-11-cel-i-067-bar-glyph-motion/strip-scale-1.png`, the Bluetooth piece powered off (top row) and on (bottom row), one frame every 44 ms, 40 x 32 px crops at scale 1, raw frames `frame-01..08.png`. The rune dims to the faint ink and the slash draws from the upper left; powering on, the slash is taken back and the rune lights.
  - Final review (Fable 5.2, high, round 1): one defect fixed (a frame arriving after the glide had ended left the glyph in its old state; `settling` is now set after the build, test `a_late_frame_lands_the_glyph_it_finds_in_flight`). Nits not changed: a move in flight under a newly set reduced motion finishes (at most 500 ms); the bell keeps `TextHi` in Do-Not-Disturb as before; the fallback in `conn_glyph::glyph` for a context with no controls is used by tests only. No second round: the fix is a few lines with its own test.

Canonical owner of the moving glyphs: `celestina_app::controls::toggle`. The bar owns one `ControlSurface` beside its `Tree` and builds its pieces inside it; the pieces read it through `BarCx::controls`. No old path was removed: the pieces' icon calls for these four glyphs are replaced; the volume piece's level icons stay only in the Island's subtitle (`face_of`). Dependency direction unchanged (ADR 0016).

## Visible differences from the preview (section 4, column `Nuevo`)

| Difference | Cause |
|---|---|
| The speaker has no low or medium variant: it is the speaker with its waves, muted or not | the preview's glyph has one speaker; the old piece changed icon with the level |
| A Wi-Fi radio that is on with no link draws the dimmed arcs (20 %, 2 px lower) in faint ink, not the plain faint icon | the preview's off glyph; the piece's states have no other mapping |
| A Wi-Fi radio switched off still shows the `unplug` icon at once, with no motion | the preview does not cover that icon; the radio-off glyph is the author's call |
| A connected Bluetooth device and a connecting Wi-Fi keep the accent ink | the pieces' ink per state is today's; the preview's bar uses no accent |
| The bell keeps the bright ink while Do-Not-Disturb is on | the preview dims the whole piece (`.offp`); the bell was never dimmed |
| Wi-Fi arcs wait 80 and 160 ms turning on and fall together turning off; the preview waits 100 and 200 ms and staggers the fall | constants from SC1 (`ARC_STAGGER`), shared with the Island's rows |
| The speaker's cross strokes are 6 grid units long (dash 9), the preview's 5 | `glyph::SPEAKER_CROSS`, shared with the slider (SC3) |
| The nest shows the rune in the faint ink from the first frame of the change | the ink follows the state at once (the preview's `.offp` colour); only the strokes glide |

## Limits

- One glyph (Bluetooth) was captured. The fake NetworkManager cannot change a link while running (`DeactivateConnection` is only noted), so the Wi-Fi arcs, the bell and the speaker were not captured; unit tests cover them without GL.
- The first change shows after 0.6 to 1.0 s in the nest; the delay was not traced (the BlueZ worker or the nest's load) and is not part of the motion.
- The strip is at output scale 1 only; scale 1.5, light mode, text scale other than 1, hover and the live session were not checked.
- The nest background is a photograph: no compositor blur as on the live session. The preview was not rendered next to the strip; the differences above come from reading it.
- The author validates on screen (`VAL-CEL-I-067`).

## Follow-up

A decision for the author: the Wi-Fi radio switched off could draw the dimmed Wi-Fi glyph (arcs falling) instead of `unplug`, as the preview's bar shows. The sun glyph of the brightness slider and the preview's other glyph paths stay open as in SC3.

## Landing

- **Base revision:** `b62214fa07f26f48aafefce3ddd2b391d7f00a74`
- **Tier:** large (milestone, 4 zones: celestina/crates/celestina-app, celestina/src/bar, celestina/src/island, celestina/src/pieces)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier large, full smoke, manifest source_fingerprint sha256:970b5b014eff9447b571e573ff8b007e0029bd1aff830c30b89909bf7e359643, verification_fingerprint sha256:4a845ec1efa117fce123c508dc41421319a1e307a50fba5ca7abe7a49a2f518a
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
