# Evidence: CEL-I-065, the level panel's capsule sliders

- **Date:** 2026-12-11
- **Scope:** unit SC3 of `docs/superpowers/plans/2026-12-11-shell-controls-plan.md`: `celestina/src/osd/{popup,audio_rows,monitor_rows}.rs`, `island/{mod,view}.rs`, `sheet/{body,mod}.rs`, `copy.rs`
- **Environment:** toolchain pinned by `celestina/rust-toolchain.toml`, `cargo -j 3 --locked`, session worktree `unit/celestina/CEL-I-065`, debug build, nested niri through `scripts/nest-run.sh` and `scripts/dev-session.sh --once` on a fake system bus and fake `wpctl`, never the live session
- **Artifact:** not applicable (no production build run in the worktree)
- **Approved preview:** `docs/superpowers/specs/2026-12-11-shell-controls-preview/index.html`, section 2, column `Nuevo`, approved by the author on 2026-12-11

## Procedure

```sh
cd celestina
cargo test -p celestina --locked --lib -j 3
cargo test --workspace --locked -j 3
cargo clippy --workspace --all-targets --locked -j 3 -- -D warnings
cargo fmt --all -- --check
# nest: shell on the fake system bus with a fake wpctl (2 sinks, 2 sources,
# 3 applications); a click on the volume piece, then on the `Aplicaciones`
# header, then `niri msg action screenshot-screen`, at scale 1 and 1.5
cd .. && bash scripts/check-architecture-contract.sh
python3 scripts/session-checks.py celestina
```

## Result

- **Exit:** 0 for every command above.
- **Observed:**
  - `celestina` lib tests pass (the `osd` group: 162). Workspace tests, clippy and `fmt --check` are clean.
  - Every level slider is the suite's capsule: 28 px at rest (measured 28 px at scale 1), 30 px of fill at a 2 % level (the third application), the speaker or microphone glyph inside the fill. The sheet draws no `Silenciar` row and no round mute button.
  - A click on a glyph asks for the same `ToggleMute` commands as the old switch and moves no level; a drag that starts on it moves none; a drag past either end pins 0 or 100; a slider with no reading takes no input.
  - The sheet keeps its height when the pointer makes a slider grow: the slider's node reserves 34 px from rest.
  - Captures: `2026-12-11-cel-i-065-level-sliders/{volume,volume-apps}-scale-{1,1.5}.png`. At 1.5 no glyph or label is clipped.
  - Final review (Fable 5.2, high, round 1): one defect fixed (an arrow key raised a level above 100 % down to 100; a raise now never lowers it, with a test). Stale comments and the ledger row's areas fixed. No second round: the fix is one line with its own test.

Canonical owner of the slider: `celestina_app::controls::slider`; the sheet's `LevelCore` holds one `ControlSurface` beside its `Tree` and routes keys and pointer through it first. Old path removed: `mute_row`, the applications' round mute button, `view::switch` with `SWITCH_TRACK` and `SWITCH_KNOB`, `copy::MUTE` and `copy::MUTE_MICROPHONE`. Dependency direction unchanged (ADR 0016).

## Visible differences from the preview (section 2, column `Nuevo`)

| Difference | Cause |
|---|---|
| The sheet opens with the piece's glyph and level, and the microphone has its own heading with its level | the sheet's structure (CEL-I-004, CEL-D-008) stays; this unit changes the slider only |
| The output and input sections are folding headers with a device row, not plain labels | the device lists already exist and the preview does not show them |
| Application names take a 90 px column and cut long names in the middle | the preview's width; `fit_middle` as before |
| Compact rows (device rows, headers) are 34 px high, not 26 | they are as high as the slider's token height (plan decision 6) |
| Arrow keys step by 5, the suite's slider by 1 | the shell steps by the audio verbs' step; `step_key` in `LevelCore` takes the arrows before the seam |
| The brightness slider has no glyph | `SliderGlyph` has no sun (plan decision 4); the author decides |

## Limits

- Hover (34 px, white knob), press, drag, the muted grey fill, the disabled state, light mode, text scale other than 1 and the brightness sheet were not captured. The nest had no brightness device. Unit tests cover them without GL.
- The nest background is a photograph: no compositor blur as on the live session.
- The author validates on screen (`VAL-CEL-I-065`).

## Follow-up

`celestina_ui::Slider`, `view::slider` and `Tree::slider_at` have no product consumer left; a later unit removes them. A sun glyph for brightness waits on the author.

## Landing

- **Base revision:** `6655347e469d126a994c9e772c0e4e10dce7778a`
- **Tier:** large (milestone, 4 zones: celestina/src/copy, celestina/src/island, celestina/src/osd, celestina/src/sheet)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier large, full smoke, manifest source_fingerprint sha256:d6ec44666f4ae4b96debf730d45ca419f85ea00094f81cf32e963bb6e7c4bfcb, verification_fingerprint sha256:4a845ec1efa117fce123c508dc41421319a1e307a50fba5ca7abe7a49a2f518a
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
