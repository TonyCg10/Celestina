# Evidence: window thumbnails in the mini mission control (CEL-D-023)

- **Date:** 2026-11-29
- **Scope:** `celestina:` unit `CEL-D-023`: each tile of the mini mission
  control shows a still picture of its window, taken through niri's per-window
  `ext-image-copy-capture` and served by the Melibea niri fork.
- **Environment:** worktree `celestina-CEL-D-023` at `388c7536` for the first
  run (see "Rerun on the fixed build" for `e5e449ec`); Rust 1.97.1;
  nested patched niri 26.04 (`v26.04-70-g616541b1`, the U05 build installed in
  `~/.local/lib/celestina/niri`) in the author's session, one output, 628 x 672
  logical px at scale 1.5 and 942 x 1008 at 1.0 (the host sizes the nest's
  window). For check 5, stock niri 26.04 (`8ed0da4`, `/usr/bin/niri`).
- **Artifact:** release `celestina` built from `388c7536` in a private Cargo
  target (`~/.cache/cel-d-023-tgt`). Not installed and not deployed.
- **Preview:** the bar and workspaces preview, version 1, mission control M1
  with thumbnails, approved by the author on 2026-11-28, private artifact
  <https://claude.ai/artifact/Xqhs647wiC754pPhD4Dfz2>. The session that ran
  these checks cannot open that artifact, so the nest is compared with the
  spec's drawing text (section 6), not with the preview itself.

## Procedure

### Fast checks and builds

From `celestina/` at `388c7536`, with `CARGO_TARGET_DIR=~/.cache/cel-d-023-tgt`:

- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets --locked -- -D warnings`
- `cargo test --workspace --locked`
- `cargo build --release --locked --bin celestina`
- `cargo build --release --locked -p celestina-lock -p celestina-lock-verify`
- `cargo build --release --locked --example fake-mpris-player`
- `cargo build --release --locked --offline --example fake_system_bus`
- `timeout -k 60 2700 sh scripts/smoke.sh --binary <target>/release/celestina --only bar,overview`,
  under `env -i` with a private home, fake `wpctl` and `pactl`, DDC and the
  backlight off and no system bus

### Nest probe

Three nests, one at a time, each through `scripts/dev-session.sh --own-bus
--monitor none --once --probe` inside `scripts/nest-run.sh`'s host lock
(`nest_lock_acquire`), under `env -i` with a private home, `CELESTINA_DDC=0`,
`CELESTINA_BACKLIGHT=0`, fake `wpctl` and `pactl`, no system bus, and a guard
that aborts when the display, socket or bus is the host's. `RUST_LOG` was
`info,celestina=debug`. Each nest ran under `timeout -k 60 2700`; each ended
through `celestina quit` inside the nest, so no signal was sent.

- Scale 1.5 and scale 1.0, patched niri: checks 1 to 4, 6 and 7.
- Scale 1.5, `CELESTINA_NEST_NIRI=/usr/bin/niri` (`dev-session.sh` honours it):
  check 5.
- Five earlier nests at 1.5 only found mistakes in the probe script (an empty
  niri override read as set, wrong argument order of two helpers, a colour test
  that read windows behind the menu, a close racing a window count). They are
  not evidence. No product code showed a defect in them.

How the nest was driven:

- **Pointer.** The sessions' virtual pointer (`zwlr_virtual_pointer_v1`):
  right click on the workspaces piece to open the menu, left click to open the
  list, motion to hover. No test-only path opened the menu.
- **Keyboard.** `wtype`, a virtual keyboard on the nest's display, for Escape.
- **Windows.** Small GTK 4 programs painted one colour with a darker band across
  the top 12 % and a white band across the bottom 10 %; made-up titles all
  starting with `TT-`. Two of them carry app ids that a nest window rule blocks
  out of `screencast` and `screen-capture` (one id each). Windows are on
  workspace 1 (red, green), 2 (blue) and 3 (the two blocked ones). The window
  program can repaint a window and close it on command.
- **Captures.** `grim` on the nest's display only, cropped to the menu. The
  colour checks read the tile area of the menu in memory and print only
  yes or no; no pixel value, mean colour or title goes to any log.
- **Memory.** `VmRSS` of the shell's process in `/proc`, found as the process
  of the shell's binary that holds this nest's `NIRI_SOCKET`.

## Result

| Check | Result |
|---|---|
| `cargo fmt --all --check` | exit 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit 0 |
| `cargo test --workspace --locked` | exit 0, 3333 passed, 0 failed, 2 ignored |
| Release builds (four commands above) | each exit 0; one warning in `celestina-wayland` while building the lock (`key_repeat_input` never used), a crate this unit does not touch |
| Three nests | each exit 0, probe exit 0, probe printed `probe done` |
| Smoke, `--only bar,overview` | exit 0, `smoke: OK (only: overview,bar)`; first attempt of both phases; `bar` rest_frames=0 late=0; the overview phase saw no frame at rest after the panel closed |

### What the nest showed, per check

Captures are in `2026-11-29-cel-d-023-window-thumbnails/`. Each is the menu
only, cropped; the tile colours are the stand-in windows'.

1. **Tiles show the window's colour: seen**, at 1.5 and at 1.0. The tiles of
   the active workspace (red, green) and of the hidden one (blue) show their
   window's colour and its darker top band, as a rounded picture that covers
   the tile, anchored top-left. The window is tall, so the tile shows its upper
   part and the white bottom band is cut, as the cover placement says. The
   focused window's 1.5 px outline lies over the picture with no grey rim
   between them. Hover lightens the picture under the pointer.
   [1.0](2026-11-29-cel-d-023-window-thumbnails/open-1.0.png),
   [1.5 and hover](2026-11-29-cel-d-023-window-thumbnails/open-and-hover-1.5.png),
   [outline at 4x](2026-11-29-cel-d-023-window-thumbnails/focused-outline-4x.png).
2. **Blocked and closed windows keep the icon: seen**, with one reading to
   state. Both `block-out-from` values (`screencast`, `screen-capture`): the
   two tiles on workspace 3 kept the icon at both scales and the log has the
   failure lines below. A window closed 0.15 s after the menu opened, and a
   window closed after its picture had arrived, both left the menu: niri drops
   the window from the list, so the tile is gone with its picture and no stale
   picture was left on screen. The spec's case of a closed window whose tile
   stays listed did not occur.
   [early close, reopen, travel](2026-11-29-cel-d-023-window-thumbnails/closed-early-reopen-travel-1.5.png).
3. **A window opened with the menu up, and a resized one: seen.** A new window
   got its picture within 2.5 s at both scales. The window was then floated and
   resized to 400 x 200 and to 150 x 400: the tile took each shape and drew the
   same picture again, cropped top-left (in the wide tile the top band takes
   about half of the height, because the picture is the earlier tall one). No
   new capture was taken, as designed.
   [three states](2026-11-29-cel-d-023-window-thumbnails/opened-while-open-then-resized-1.5.png).
4. **Close, reopen, travel: seen.** After closing the menu, repainting one
   window orange, closing the blue one and opening a violet one, the next
   opening showed orange and violet pictures and no blue and no old green. From
   the list, repainting that window teal and going back by a right click showed
   teal and no orange. Same result at both scales.
   [reopen and travel back](2026-11-29-cel-d-023-window-thumbnails/closed-early-reopen-travel-1.5.png).
5. **Stock niri without the protocol: seen.** With `/usr/bin/niri` (26.04
   `8ed0da4`) the menu opened with the icon on every tile, the shell kept
   running, and the log held one line, `window shots: no window capture for
   opening 1`.
   [icons](2026-11-29-cel-d-023-window-thumbnails/stock-niri-icons-1.5.png).
6. **Log holds no title and no pixel: seen.** In each of the three runs the
   shell's output and error files held no title (searched for the shared `TT-`
   prefix of every title set) and none of: `rgb(`, `rgba(`, `#rrggbb`,
   `0xrrggbbaa`, `pixel`, `mean colour`. The patched runs hold one `window
   shots: window N failed: the compositor refused the capture` line per
   failure: 14 lines per run, two blocked windows in each of seven openings,
   each with its window id and no other detail. The stock run has the one line
   above. This does not search for every possible encoding of a pixel.
7. **Resident memory: seen, with a reading that is not a release.** `VmRSS` of
   the shell, in kB:

   | Run | Before the first opening | Menu open | After closing |
   |---|---|---|---|
   | 1.5, patched | 103908 | 111252 | 111244 |
   | 1.0, patched | 104304 | 111380 | 111380 |
   | 1.5, stock (no pictures) | 103728 | 108400 | not taken |

   The opening raises the resident size by about 7.3 MB patched and 4.7 MB with
   no pictures, so the pictures are about 2.6 MB of it for five windows (three
   of them with pictures). Closing the menu did not lower it. Four more
   openings and closings stayed between 111800 and 111808 kB at 1.5 and at
   111404 kB at 1.0, so it does not grow, but this does not show that the
   pictures are released: the allocator may keep the pages. The spec's release of pictures is covered by unit tests, not by this
   reading.

### Beside the preview

The approved preview could not be opened, so no side-by-side was made. Against
the spec's drawing text, the nest shows the picture in place of the fill and
the 24 px icon, covering the tile and keeping proportions, anchored top-left,
clipped to a rounded corner, no animation as the picture arrives (it is on the
first frame after the capture), the caption unchanged, hover lightening the
picture and the outline above it. The corner radius was judged by eye at 4x,
not measured.

## Rerun on the fixed build (`e5e449ec`)

The sections above are the first run, on `388c7536`, kept as history. Since
then the unit changed: a simplify commit; a fix commit after the final review
(an opening ends and its textures are freed without waiting for a frame, through
`Island::settle_window_shots` after input, messages and frames plus a timer
message `WindowShotsDue`; the capture link is pumped while idle and dropped when
dead; `OpenError`; pictures of windows that leave an open menu are released
after their tile fades); and a rebase onto origin/main `520765af` (CEL-D-025
ring outside the tile, CEL-D-026 keyboard focus scroll). So the first run does
not cover that code.

- **Build:** worktree head `e5e449ec`; `cargo build --release --locked --bin
  celestina` exit 0, same private target. Nest: the same patched niri
  (`v26.04-70-g616541b1`), same kit and probe, one nest at scale 1.5, `env -i`,
  private home, no system bus, guard on, `RUST_LOG=info,celestina=debug`. Nest
  exit 0, probe exit 0, `probe done`; ended by `celestina quit` inside the nest,
  no signal.
- **Fast checks on `e5e449ec`**, from `celestina/`: `cargo fmt --all --check`
  exit 0; `cargo clippy --workspace --all-targets --locked -- -D warnings`
  exit 0; `cargo test --workspace --locked` exit 0, 3344 passed, 0 failed,
  2 ignored.
- **Smoke, `--only bar,overview`**, after the nest, through the kit's `env -i`
  wrapper under `timeout -k 60 2700`: exit 0, `smoke: OK (only:
  overview,bar)`; `bar` rest_frames=0 late=0; no frame at rest after the
  overview closed.

Checks, scale 1.5 (colour verdicts recomputed offline from the saved shots
with a tile-area crop, as in the first run):

| Check | Result on `e5e449ec` |
|---|---|
| 1 Tiles show the window's colour | seen: red, green (ws 1) and blue (hidden ws 2) show their colour; outline and hover as before |
| 2 Blocked and closed windows | seen: the two blocked tiles keep the icon; a window closed 0.15 s after opening and one closed after its picture left the menu with its tile, no stale picture |
| 3 Opened while open, resized | seen: cyan picture on the new tile, and again after the resize to 400 x 200 and to 150 x 400 |
| 4 Close, reopen, travel | seen: reopen shows orange and violet, no green and no blue; after the list and back, teal and no orange |
| 5 Stock niri | not repeated |
| 6 Log | seen: no `TT-` title and none of the pixel patterns in the shell's output and error files; 14 `window N failed: the compositor refused the capture` lines (windows 5 and 6, seven each), ids only |
| 7 Resident memory | seen, no release shown (below) |

`VmRSS` of the shell, kB: before the first opening 103908; menu open 110144;
after closing 110160; open again 110840, closed again 110832; three more
cycles 110876, 110880, 110880. It does not grow. Closing did not lower it, as
in the first run (111252 open, 111244 closed on `388c7536`), so this still does
not show a release; the allocator may keep the pages.

Not checked on `e5e449ec`: the new "opening ended, textures freed without a
frame" behaviour in the shell's log. The code has no debug line for the end of
an opening or for a freed texture, and adding one would change product code,
which this rerun does not. That behaviour rests on the unit tests; the nest
shows only that nothing broke (pictures still arrive, leave, refresh, and the
shell stays up and flat in memory). The new capture is not added: it shows the
same as `open-and-hover-1.5.png`.

The scale 1.0 and stock niri runs were not repeated on `e5e449ec`; their
results above are from `388c7536`.

## Defects

None seen in the nest, on `388c7536` or on `e5e449ec`. The checks aimed at a defect (no picture, wrong
crop, outline under the picture, flash, crash, title in the log) were all
negative on the final nests. A flash was looked for only in the
settled captures; no burst of frames was taken while the pictures arrived.

## Limits

- Nest only, with stand-in colour windows and virtual input; the pictures are
  flat colours, so a wrong scale, a swapped channel or a texture error that
  keeps the colour would not show. Orientation is told only by the top and
  bottom bands.
- The tile colour tests read an area of the menu's tile rows and need 400
  device pixels of a colour within 14 of the window's; a picture of a similar
  colour would pass. The captures were also looked at.
- The first-run results at scale 1.0 and on stock niri are for `388c7536` only.
- One output. Two outputs with menus open at once, scale 4K and 1.25 not run.
- Not run: a real window that is frozen, a locked session with the menu open,
  Chromium or Electron windows, a translucent window, fullscreen windows,
  more than the 64 tiles the menu draws, the opening's time cost (no hitch was
  measured, none was looked for by timing).
- The preview was not opened (see above).
- `RUST_LOG` was `info,celestina=debug` so that the debug lines exist; the
  default level would hold none of them.
- No production script ran, no `land-unit.py`, nothing installed.

## Follow-up

`VALIDATION.md` row `VAL-CEL-D-023`, for the author, after the next login with
the installed niri: real windows in the live session, a 4K monitor and two
monitors, a window whose process is frozen or suspended (M12), a lock with the
menu open, and whether the opening shows a hitch.

## Landing

- **Base revision:** `68ed657726d2967c6474162c2c8fdc316afd6c99`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:473a5a118d37cb3e25959673aa0341a7ed2e949f04551ac7c125b9851c29e06d, verification_fingerprint sha256:f469fae527d3d0d88cab1521c14374b34f491379883a72ea33f308ea3ea094c6; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:8cc9fff1cdc91b26ade53b16c239c457c39d83b2ce2bcc3bda51b6e10b71aca4, verification_fingerprint sha256:bdf1f01d055fc0616141444c2e06baaf7d79efae197885f3f16168729c9be91b
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
