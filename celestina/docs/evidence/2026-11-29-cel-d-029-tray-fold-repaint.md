# Evidence: the folded tray card is drawn at once (CEL-D-029)

- **Date:** 2026-11-29
- **Scope:** light unit; `CEL-D-029`; `celestina/src/island`, the ledger row and `VAL-CEL-D-029`. No preview: it restores the approved fold of `CEL-D-016`
- **Environment:** worktree `celestina-CEL-D-029` on `dfe78085`, then rebased on `06d96e85`, where `fmt`, `clippy` and the tests ran again (3410 passed, 0 failed, 2 ignored; nest and smoke not repeated); Rust of `celestina/rust-toolchain.toml`; release build in the private target `target/d029`
- **Artifact:** release `celestina` of the branch, built before the last change, which moved a test helper only; not deployed

## Cause and fix

`overflow_row_gesture` toggles the card through the sheet's body, which does not move the sheets' revision. A fold returns no action, so `Island::route` asked for no frame. The toggle now marks the Island stale, as `toggle_tray_card` does on the Tray page, which did not have the defect. `route` takes its frame decision from `dispatch_for_frame`, which the tests call.

## Procedure

```sh
cargo test --locked -p celestina --lib -- _card_by_its_row
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked --workspace --bins --examples
timeout -k 60 2700 sh scripts/smoke.sh --binary <target>/release/celestina --only bar,osd,notify
bash scripts/check-architecture-contract.sh && bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
```

The nest ran `scripts/dev-session.sh --own-bus --monitor none --scale 1.5 --once ... --probe ...` under the host nest lock and `env -i`, with a private home, fake `wpctl`, `pactl`, `brightnessctl` and `ddcutil`, `CELESTINA_DDC=0`, `CELESTINA_BACKLIGHT=0`, no system bus and a guard that refuses the host's display, socket and bus. Eight fake tray items were hidden from the bar; input was a virtual pointer and `wtype`. The smoke ran under the same clean environment.

## Result

- **Test first:** `folding_a_row_card_by_its_row_asks_for_a_frame` failed without the fix (also with it removed again on `dfe78085`) and passes with it: right button on an open card and on a waiting one, and the Menu key. `folding_a_page_card_by_its_row_asks_for_a_frame` passed before too: it locks the Tray page.
- **Exit:** `fmt`, `clippy -D warnings` and the three contracts exit 0; tests 3361 passed, 0 failed, 2 ignored; `smoke: OK (only: notify,bar,osd)`, exit 0. 83 lines outside documents.
- **Nest** ([sheet](2026-11-29-cel-d-029-tray-fold-repaint/s01-before-after.jpg), top the release of `main` 1.47.1, bottom the branch; columns: card open, button pressed, 0.5 s and 3 s after the release, after a 1 px motion, card open by the Menu key, 0.5 s and 3 s after the second Menu key, after a middle click): on `main` the card stayed on screen after both folds, 3 s and the motion included; on the branch it was gone 0.5 s after each. The middle click closed the window on both. No panic or layout fault in either log. A first run, which ended the virtual pointer right after the click, showed the right button's fold drawn on `main` too (cause not investigated), so the sheet comes from a run that keeps the pointer across the captures.
- **Review:** 1 round, Opus (the implementer was Sonnet 5.5), `/code-review high`: no correctness defect, none to fix; 2 findings deferred.

## Limits

- Fake items, a nested compositor, one scale and one output; not the author's session (`VAL-CEL-D-029`). Shift+F10 shares the Menu key's branch and was not run. No test covers `route` turning the decision into the surface's request; the nest does. The full smoke is the landing's.

## Follow-up

- The overflow body's toggle and drop still skip the sheets' revision; a `Sheets` method that bumps it would own that rule. `tray_menu_failed` draws today because `app.rs` asks for the frame.

## Landing

- **Base revision:** `06d96e8509eb86f7fb0f73ca492bad5f12456381`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:3c7a3a9ffdc280872dae7caf248114a912118c012cd1cc454da8d84659c55c19, verification_fingerprint sha256:f469fae527d3d0d88cab1521c14374b34f491379883a72ea33f308ea3ea094c6
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
