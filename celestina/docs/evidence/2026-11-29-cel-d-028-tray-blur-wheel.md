# Evidence: tray row blur by distance and window-first wheel (CEL-D-028)

- **Date:** 2026-11-29
- **Scope:** `CEL-D-028`; `celestina/src/tray`, `celestina/src/sheet`, `celestina/src/island/tests`, the ledger row and `VAL-CEL-D-028`
- **Environment:** worktree `celestina-CEL-D-028` on `198baad4`; Rust of `celestina/rust-toolchain.toml`; private Cargo target `target/d028`; the first nest and the cost runs below used the release build before that rebase (documents only) and before the review's fixes (the reveal rule only); a second nest and the last smoke used the final code
- **Artifact:** release `celestina` of the branch; not deployed (the landing builds and verifies)
- **Preview:** "Bandeja: desenfoque y rueda", version 2, curve D and wheel 1, approved by the author on 2026-11-29 (an artifact private to the author)

## What changed

- The rows around an open card now follow the distance from it: 0.3, 1.3, 3.3 and 6 px for one, two, three and four or more rows, at 98, 85.5, 73, 60.5 and (from five rows) 50 % opacity. Before, they were 1.5, 3 and 6 px with an opacity tied to the blur. `blur_level` and `row_opacity` in `tray/card.rs` own both; the Tray page uses the same card and so the same curve.
- In the hidden-apps window a card is at most the window less its own row (434 of 496 px). With a card open, the wheel scrolls the window first and gives what is left to the card's menu, in both directions. The window scrolls to show a card that arrives, drills or grows, until its height settles or the user turns the wheel; once the wheel has moved the window, a menu that only grows leaves it there until the next drill or a new card. A sideways gesture does not count. The keyboard focus in the card scrolls the window too. The window shows a scroll bar for 800 ms after it moves.
- Without a card the wheel is unchanged: over a row of a window that fits, it goes to that app. The Tray page's cap and wheel are unchanged.

## Procedure

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked --workspace --bins --examples
timeout -k 60 2700 sh scripts/smoke.sh --binary <target>/release/celestina --only bar,osd,notify
bash scripts/check-architecture-contract.sh && bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
```

The nested look ran `celestina/scripts/dev-session.sh --own-bus --monitor none --scale 1.5 --once ... --probe ...` under the host nest lock and `env -i` with a private home, fake `wpctl`, `pactl`, `brightnessctl` and `ddcutil`, `CELESTINA_DDC=0`, `CELESTINA_BACKLIGHT=0`, no system bus and a guard that refuses the host's display, socket and bus. The nested output was 628 by 672 logical. Eight fake tray items with `com.canonical.dbusmenu` menus (one of 64 entries) were hidden from the bar. Input was a virtual pointer and `wtype`.

## Result

- **Tests:** 3359 passed, 0 failed, 2 ignored; `fmt`, `clippy -D warnings` and the three contracts pass. The new tests failed before the code (14 on the curve and the wheel; the keyboard, late-submenu, growing-card, sideways-wheel and still-window ones before their own change).
- **Smoke:** `smoke: OK (only: osd,notify,bar)`, exit 0, on the release build of the final code under the same clean environment; notify `rest_frames=2` (4814 frames over 2 surfaces), bar `rest_frames=0` (1348 frames), osd 1415 frames. An earlier run, before the review, also passed. No smoke phase opens a tray menu.
- **Blur by distance** ([sheet](2026-11-29-cel-d-028-tray-blur-wheel/s01-blur-by-distance.jpg)): with the card on the first row, the next row reads sharp, the second slightly soft, the third clearly blurred and the rest strongly blurred. At scale 1.5 the 0.3 px of the nearest row is under the painter's 0.5 buffer px minimum, so that row shows its 98 % opacity only.
- **Wheel** ([down](2026-11-29-cel-d-028-tray-blur-wheel/s02-wheel-down.jpg), [up](2026-11-29-cel-d-028-tray-blur-wheel/s03-wheel-up.jpg)): the 64-entry card opens with the window moved just enough to show it; the wheel moves the window to its end and then the menu; upwards the window returns first and then the menu. The thin bar shows while the window moves.
- **Last row, keyboard, fold with Escape** ([sheet](2026-11-29-cel-d-028-tray-blur-wheel/s04-last-row-keyboard.jpg)): the window scrolls to the card of the last row; after the wheel took it back to the top, six Down presses brought the focused entry into view; Escape folded the card and the list returned. With no card, a wheel over a row sent `Scroll(-2, vertical)` to that app.
- **Reduced motion and the Tray page** ([sheet](2026-11-29-cel-d-028-tray-blur-wheel/s05-reduced-and-page.jpg), [page card](2026-11-29-cel-d-028-tray-blur-wheel/s06-page-card.jpg)): the card and the scroll are in place 120 ms after the press; the page's card keeps its own scroll.
- **Cost of the blur layers.** Both builds use three layer sizes at scale 1.5 (before: 1.5, 3 and 6 px; now: 1.3, 3.3 and 6 px, the 0.3 px row drawn plain). With `--metrics`, the release builds of `main` and of the branch ran the same script twice each (four rounds of window, card on the first row, 120 wheel events, fold). `cpu_p50_ms` 0.107 and 0.141 before, 0.103 and 0.100 after; `cpu_p99_ms` 0.634 and 0.646 before, 0.610 and 0.622 after; `cpu_max_ms` 3.3 before, 6.6 and 6.8 after; `late=0` everywhere. In one run with per-frame logs, the frames of the unfold and rest phase averaged 0.47 ms of CPU submit before and 0.65 ms after (the card is 434 px tall instead of 140), and the wheel frames after averaged 0.53 ms at about 1150 frames a second, so a whole frame took under 1 ms on this machine. The wheel phase of `main` is not comparable: its card was short and the wheel went to the app.
- **At rest:** with a card open and no input, the branch stopped drawing when the scroll bar's 800 ms ended.

- **Final code** ([sheet](2026-11-29-cel-d-028-tray-blur-wheel/s08-final-build.jpg)): a long card opens shown; two turns down move the window to its end and then the menu; a turn up returns the window with the menu left where it was; the last row's card is shown and six Down presses focus its entry. No error, panic or layout fault in the shell's log.

## Defects and notes

- **Existing, not fixed here:** pressing the open row again folds its card but no frame is drawn until the next input ([sheet](2026-11-29-cel-d-028-tray-blur-wheel/s07-fold-not-repainted.jpg)). `overflow_row_gesture` in `island/sheets.rs` folds without marking a change; this unit does not touch that file.
- A card that does not fit under the window's current scroll moves its own row: a second press at the same point then lands on the menu. This follows the approved preview, where the window scrolls to show the card.
- In this nest frames are not paced by the output, and both builds drew continuously while the pointer rested on the open chevron's window. Not investigated.
- The scroll bar's linger asks for frames for its 800 ms, as the menu pane's own bar does.

## Limits

- Fake items on a nested compositor, one scale (1.5), one output; no Steam or other real menu. Scale 1.0, a second output and AT-SPI were not run. The drill-in that grows the card, the late submenu and the menu that grows after opening were seen in tests only.
- The wheel upwards over a scrolled window moves the window before the card's menu, so part of a tall card can leave the view while its menu scrolls. That is the approved order.
- The nest shows the shell's own blur; niri's blur behind the window and the look on the author's monitor are for `VAL-CEL-D-028`.
- CPU submit time is not GPU time; no GPU counter was read.

## Review

Two rounds by Opus (the implementer was Sonnet 5.5) with `/code-review high`. Round 1: one important finding (the window did not follow a card that grew after opening) and a minor one (a sideways wheel stopped the follow), both fixed; one finding on very short surfaces rejected, because `focused_rect` needs a card box over 1 px, and round 2 agreed. Round 2: both fixes confirmed; one minor finding (a wheel that moved nothing also took the window), fixed and checked by the session with its test.

## Follow-up

- The fold that is not drawn (above), existing since `CEL-D-016`.
- The hidden-apps window keeps the room it measured when it opened: if the output's size or scale changes while it is open, the card's cap follows the old room (existing; the taller cap makes it show more).

## Landing

- **Base revision:** `198baad4f706c51cdf7a9fcd54b41adfa2352d28`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:ca1ce8271043a54821e40adcc7ecbe1c19e057e155051950d4dc9cf49aefbc52, verification_fingerprint sha256:f469fae527d3d0d88cab1521c14374b34f491379883a72ea33f308ea3ea094c6
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
