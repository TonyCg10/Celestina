# Evidence: the keymap dot (CEL-D-033)

- **Date:** 2026-11-30
- **Scope:** `celestina:` unit `CEL-D-033`, an ordinary `milestone`; it touches
  the smoke, a sensitive path. Design and plan:
  `docs/superpowers/specs/2026-11-30-celestina-keymap-dot-design.md` and
  `docs/superpowers/plans/2026-11-30-celestina-cel-d-033-plan.md`.
- **Environment:** worktree `celestina-CEL-D-033`, from `origin/main`
  `796cc559`; `origin/main` `2bdbd662` (`CEL-D-032`, taller tray menus) merged
  at `0cb1eb38`. Nest compositor `~/.local/lib/celestina/niri`
  (`v26.04-80-g07b682b5`); Rust as `celestina/rust-toolchain.toml` pins.
- **Artifact:** the release build of `6030b773`, the last code commit, in a
  private target, `celestina` sha256
  `b2922c9b2f9bcbeb6287505053e061d17ded1946fc2c9a5ec10078b49c9f174e`. Nothing
  was deployed; the installed shell was not replaced.

## Preview

Keymap dot preview, version 2, variant A, approved by the author on
2026-11-30: <https://claude.ai/artifact/F8kEAcronB8hrvcjfspK9M>.

## Procedure

From `celestina/`, then the three guards from the root:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
```

The smoke, on the release binary, under `env -i` with private homes, fake audio,
brightness and DDC tools and no host bus or niri socket:

```sh
timeout -k 60 2700 sh scripts/smoke.sh --binary PATH --only keymap
timeout -k 60 2700 sh scripts/smoke.sh --binary PATH
```

Nests by hand: `scripts/dev-session.sh --own-bus` under the same guard and the
host-wide nest lock, sized by an outer nest, driven by a virtual pointer. The
profile held a copy of the author's `binding-mode` blocks with every spawn
target replaced by `true`, the design's titles, and test modes for the edge
cases.

## Result

The checks, the full smoke and captures `11` and `15` ran on `6030b773`. The
`--only keymap` runs, the other captures and the other nest observations ran
before the merge and the later fixes in `src/keymap/` and `src/app.rs`.

- **Checks:** all six exit 0; `cargo test` 3674 passed, 0 failed, 2 ignored
  (48 result lines). `celestina-rs/` was not changed after Task 1 and was not
  checked again.
- **Entry path:** a click of the pointer's forward button on a
  `MouseForward { enter-binding-mode "tools"; }` bind sends
  `BindingModeChanged` with `tools`; `MouseBack` leaves. `wtype` keys did not
  fire compositor binds in the nest.
- **Smoke `--only keymap`:** `smoke: OK (only: keymap)`. With `/usr/bin/niri`
  the phase printed its skip notice. With the phase edited so the pointer never
  reached the corner it failed with "did not open the card"; the edit was
  reverted.
- **Full smoke:** `smoke: OK`, exit 0, the 15 phases in the order
  `overview,notify,bar,launcher,energy,clipboard,glance,cutover,wallpaper,connectivity,osd,keymap,polkit,phone,media`,
  with no retried phase; the wallpaper phase prints its usual skip of the
  held-output variant. A first run on the earlier code stopped in `notify`: the
  session's harness had put a fake `busctl` on `PATH`, which the phase's probe
  uses.
- **At rest:** no frame in the measured stretches with the dot closed and with
  the card open, at scales 1.0, 1.25 and 1.5, over the wallpaper and over
  windows.
- **Frame cost:** CPU submit time of 64275 animated keymap frames in the
  unthrottled nests: median 0.24 ms, 99th percentile 0.85 ms, maximum 10.3 ms.
- **Pointer:** with focus following the mouse, the corner square and the open
  card kept the pointer; a hover and a click just outside the square, elsewhere
  on the surface, beside the open card and on a leaving surface reached the
  window below.
- **Behaviour:** a mode started with the pointer resting in the corner opened
  the card; a return within 150 ms cancelled the close; a mode started again
  within the fade kept the surface; a mode change kept an open card open and, to
  a smaller card that no longer held the pointer, closed it 150 ms later;
  reduced motion, switched while running, made the morph and the growth one
  step.

### Captures

In [the capture folder](2026-11-30-cel-d-033-keymap-dot/); strips read left to
right, separated by a magenta line.

| File | What it shows |
|---|---|
| `01-dot-scales.png` | the dot's pixels at 1.0, 1.25, 1.5, and 1.5 on a light fullscreen window |
| `02-dot-rest-shelf.jpg` | the whole output: dot at rest, bar, shelf |
| `03-morph.jpg` | 70 ms, 140 ms and open |
| `04-card-size-11-rows.jpg` | the longest map, scale 1.25 |
| `05-card-light-and-dark.jpg` | over a light fullscreen window and over a dark one |
| `06-card-with-bar-menu.jpg` | with the notifications menu of the bar open |
| `07-card-with-shelf.jpg` | with the shelf shown |
| `08-osd-bottom-right.jpg` | OSD after the dot, OSD over the card, card over an older OSD |
| `09-mode-change-open.jpg` | `tools` open, then 40 ms after the change to the zoom map |
| `10-leave-before-and-after-fix.jpg` | leaving: the blurred box before the fix, then 15 and 60 ms after it |
| `11-too-tall-wide-empty-unreadable.jpg` | four cards: 40 rows ending in `"+25 más"`; a long title, many chips and a bound Escape, with no footer; a map with no binds, `"Este mapa no define atajos"`; the note for an unreadable configuration |
| `12-small-output-more.jpg` | the size map on an 848x458 output |
| `13-other-maps.jpg` | zoom, monitors, windows, minimized |
| `14-reduced-motion-open.jpg` | reduced motion, 30 ms after opening and settled |
| `15-tall-tray-menu-and-hidden-window.jpg` | a 64-entry tray menu with the dot, then with the card; the hidden-apps window with a card open, with the dot, then with the keymap card |

### With a tall tray menu or hidden-apps window

Seven fake tray apps on the nest's bus, a 1274 by 698 output at 1.5. The menu
ends 8 px above the bottom and covers about x 958 to 1259, so it overlaps the corner
square (x from 1226, y from 650). Activations were read from the fake apps' log.

- The dot is drawn over the menu and over the hidden-apps window, and the open
  card covers their lower rows; the menu stays open under it.
- With the dot at rest, a click on a menu row outside the square activates it,
  also just beside and just above the square. A click in the square opens the
  card and activates nothing; without a mode the same point activates a row.
- With the card open, a click on the card activates nothing; a click on the menu
  above the card activates that entry and closes the menu.
- The hidden-apps window's right edge, near x 1227, barely reaches the square:
  clicks at x 1050 and 1215 activated its card's entry. A click at x 1250, past
  its edge, activated nothing, opened the keymap card and left the window open.

## Defect found and fixed

The compositor's blur cannot fade, so a leaving card showed a sharp blurred box
over nearly clear glass until the surface went. The card now leaves the blur
region below opacity 0.35, the rule the Island applies to a faint window
(`island::sheets`). Test: `a_nearly_clear_card_leaves_the_blur_region`, seen
failing first. The number is now written in two modules; the Island's constant
is private to it and this unit does not edit `src/island/`.

## Differences from the preview and open choices

None of these was changed.

- Leaving fades only; the preview also shrinks to 0.4. The design asks for the
  fade.
- Over a light window the glass reads grey and the quiet text (chain, footer,
  count) is about 3.5:1; the white rows are about 8.4:1.
- An OSD placed bottom right and the card overlap. The newer surface is on top:
  an OSD raised during a mode covers the card's last rows and footer.
- A chip's radius is `radius_sm`; the preview drew 6 px.
- A card at the widest 480 leaves 12 px to the surface's left edge, and its
  shadow stops there: a step of two levels on the dark wallpaper and of about
  twenty over a light window.
- A title over 64 characters in a narrow label column shows two ellipses.
- Under reduced motion the closing shape jumps, so the content's fade is not
  seen.

## Limits

- One output only: the nest's winit backend has a single output. Two or three
  outputs, and an output added or removed during a mode, ran only in unit tests.
- The loss of niri's event stream was not provoked in a nest.
- Input came from a virtual pointer. Hover feel, the glass on the real panels,
  frame pacing under vsync and GPU time were not measured.
- The apps map was looked at but not captured: its names come from the host's
  desktop entries, and the sanitized spawns collapse it.
- The keyboard's Escape in a mode, the lock over a mode and assistive
  technology were not exercised; the surface has no accessibility tree.
- The smoke phase ran on a release binary, not on a debug one.
- With a tall menu open, clicks were made only with the menu opened first, and
  the mode's keys were not tried while the menu held the keyboard.
- No build of the production artifact, no deployment, no landing.

## Review

Review: 2 rounds, 3 findings fixed, 6 deferred.

## Follow-up

`VAL-CEL-D-033`. The author's niri configuration changes at landing, with
permission. `scripts/dev-session.kdl` does not list the `keymap` namespace in
its glass rule, so the interactive nest blurs the card through xray.

Deferred from the review:

- `src/keymap/` uses helpers of `src/island/`; they need a neutral owner.
- The 0.35 blur threshold is written in the Island and in the keymap.
- A `flatpak run` with options before the id reads as the program's own name.
- Key words are matched by their exact case.
- A mode chain is not linked across included files.
- An output too low for one row gets a card taller than its surface.

## Landing

- **Base revision:** `a76c297a5ad146b93879410259e1c39437656d9c`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:6587c6893c89d94138e5c3d2dc12638f486fef6b46f32adf714050f825d04155, verification_fingerprint sha256:7203bf127fccde6bb84656b5fa9f91c2db6b02de195f49c366bca4c9665b7792; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:147a4d0d8ec6fba5fcadeb8b35c1e399a2565595eede21f1cf131f14711f1ac1, verification_fingerprint sha256:bdf1f01d055fc0616141444c2e06baaf7d79efae197885f3f16168729c9be91b
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
