# Evidence: tray menus take the output's height (CEL-D-032)

- **Date:** 2026-11-30
- **Scope:** `CEL-D-032`; `celestina/src/sheet`, `celestina/src/island`, `celestina/STATUS.md`, the ledger row and `VAL-CEL-D-032`
- **Environment:** worktree `celestina-CEL-D-032` on `796cc559`; Rust of `celestina/rust-toolchain.toml` and 1.100.0; private Cargo target `~/.cache/cel-d-032-tgt`
- **Artifact:** release `celestina` of the branch; not deployed (the landing builds and verifies)
- **Preview:** the tall tray menus preview, variant A, approved by the author on 2026-11-30 (an artifact private to the author)

## What changed

- A tray app's menu and the hidden-apps window with its cards are as tall as their content, up to 8 px from the bottom of the output: 1016 px on a 1080 px output, 1376 on 1440. Before, every one stopped at 496, because the Island's layer surface is 560 px tall and only the workspaces list could grow it. In the hidden-apps window that left a card at most 434 px, so the window and the card both scrolled.
- The surface takes the output's height from the click that opens a tray window. It does not follow the content, so no answer from an app, submenu or card needs a resize.
- Once grown, the surface keeps its height until no window is on screen. A tall window that leaves for another capsule or travels to a short menu is painted whole. This also covers the note `CEL-D-027` left about a grown list cut at 560.
- Every other menu stays at most 496 px tall. An output that has not said its height keeps the old behaviour.
- An output that changes height while a tray window is open gives the window its new room.

## Procedure

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo +1.100.0 clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked --bin celestina
timeout -k 60 2700 sh scripts/smoke.sh --binary <target>/release/celestina --only bar,overview,osd,notify
bash scripts/check-architecture-contract.sh && bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
```

Each nest ran `scripts/dev-session.sh --own-bus --monitor none --once ... --probe ...` under the host nest lock and `env -i`, with a private home and runtime directory, fake `wpctl`, `pactl`, `brightnessctl`, `ddcutil`, `systemctl`, `busctl` and `loginctl`, `CELESTINA_DDC=0`, `CELESTINA_BACKLIGHT=0`, a fake system bus, a copy of the installed niri and a guard that refuses the host's display, socket and bus. An outer stock niri gave the nest its size. Seven fake tray apps served `com.canonical.dbusmenu` menus of 4 to 65 rows, one with a submenu, three of them hidden from the bar. Input was a virtual pointer and `wtype`. The smoke used the same environment without the fake `busctl`.

## Result

- **Tests:** 3587 passed, 0 failed, 2 ignored over the workspace on the final code; `fmt`, both `clippy` runs and the three contracts pass. The new tests failed before the code they cover. Once, with another build running, `providers::brightness::tests::after_the_piece_leaves_a_redetection_reads_nothing` timed out; it passed alone and in the full runs after.
- **Smoke:** on the final code `smoke: OK (only: notify,bar,osd,overview)`, exit 0; bar `rest_frames=0` (863 frames), notify `rest_frames=2` (3205 frames over 2 surfaces), osd 746 frames. A first run, on the code before the review, failed in `notify` because the fake `busctl` of the nest kit was on its path; without it that code passed too.
- **Heights** ([before and after at 1440](2026-11-30-cel-d-032-tall-tray-menus/s01-before-after-1440.jpg), [bar menus at 1080](2026-11-30-cel-d-032-tall-tray-menus/s02-bar-menus-1080.jpg)): at 1920 by 1080 a 14-entry menu shows whole with no scroll bar, a 30-entry one stops 8 px from the bottom, the last entry of a 64-entry one comes into view with the arrows, the wheel scrolls it with the pointer still, and a submenu taller than its parent grows the window and back. At 2560 by 1440 the 30-entry menu shows whole where `main` cuts it at 496.
- **Hidden-apps window** ([1080](2026-11-30-cel-d-032-tall-tray-menus/s03-hidden-window-1080.jpg)): a card that fits scrolls nothing; its fold is drawn with the pointer still; a taller card fills the window, and the wheel moves the window and then the menu.
- **Outside press:** a press at y 900 closed the window, the catcher left and the surface returned to 560.
- **Switches** ([to the session menu](2026-11-30-cel-d-032-tall-tray-menus/s04-travel-to-session.jpg), [to the workspaces list](2026-11-30-cel-d-032-tall-tray-menus/s05-leave-to-list.jpg)): in the distinct frames of two bursts, a tall menu shrinks into the session menu and leaves towards its piece with no edge at y 560. The surface was asked for 560 only after the last window closed.
- **Notice and level** ([sheet](2026-11-30-cel-d-032-tall-tray-menus/s06-notice-and-level.jpg)): a banner and the level display are drawn over a tall menu's surface.
- **Low output** ([628 by 672 at 1.5](2026-11-30-cel-d-032-tall-tray-menus/s07-low-screen.jpg)): the 14-entry menu stops at 608 px and scrolls; the card that does not fit scrolls the window and then the menu.
- **Cost at 2560 by 1440**, `main` (1.49.0, the installed binary) against the branch, one run each of the same script (four rounds of a 64-entry menu with 120 wheel events and of a card on the hidden window): CPU submit per animated frame mean 0.289 and 0.336 ms, p50 0.249 and 0.306, p99 0.636 and 0.725; `late=0` in both; RSS at exit 105.9 and 108.4 MiB. In 10 s at rest with a menu open `main` drew no frame and the branch one, as the clock's minute changed. The nest does not pace frames, so frame counts are not compared.
- **Log:** no `ERROR` or panic in the shell's log of any nest.

## Defects and notes

- **One slow frame when a tall menu closes.** At 2560 by 1440 the first closing frame took up to 15.7 ms of CPU submit on the branch and 3.9 ms on `main`, once per close; 3 of 45347 frames of the branch's rounds were over 12 ms. The window is 2.8 times as tall. The likely cause is the offscreen blur layers sized to the window, which was not confirmed. At 165 Hz this can show as a short hitch at the start of the close.
- The preview showed the menus growing to their content. The surface behind them takes the whole output instead, which the plan the author approved records.

## Limits

- Fake apps on a nested compositor, one output per nest; no real application menu, no second monitor, no change of scale or unplugged output with a menu open.
- The shelf of minimized windows with a tray menu open was not run; it yields to any open bar menu, which this unit does not change.
- No GPU time was read. AT-SPI and the author's live session were not touched; the look on the author's monitors is for `VAL-CEL-D-032`.

## Review

One round by Opus (the implementer was Sonnet 5.5) with `/code-review high`, reading only: no critical, one important and five minor findings. The important one is fixed: after a tray window, the workspaces list could reach 1016 px on a 1080 px output instead of its 70 % (756), because the surface stayed tall; the new test failed at 1016 first. Stale comments about the grown surface are fixed. The nests above ran the code before this fix, which changes only the room of the workspaces list; the tests and the final smoke ran after it.

## Follow-up

- The slow first frame of a tall menu's close.
- After a tray window, the surface stays as tall as the output while a short window follows it, so each of its frames paints a larger buffer. This is the approved rule; shrinking once nothing tall is shown would save it.
- A press below y 560 between the click that asks for the height and the compositor's configure (0.3 ms in the nest) reaches the window under it.
- A tray window's room is counted from the top of the output. Another surface with an exclusive zone above the Island would push the window's end past the screen.

## Landing

- **Base revision:** `796cc55913426e44337438f87b2c371b0b473fa8`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:9f3523df694801817f438f6dfc391a0c664987d1e811210572c27a0154971180, verification_fingerprint sha256:be5e824b2d2e7d6db3ddc55d71740d992e44a7cc35dda470b7d20637f6f31ea3
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
