# Evidence: the mini mission control of the workspaces piece (CEL-D-022)

- **Date:** 2026-11-29
- **Scope:** `celestina:` unit `CEL-D-022`: a right click on the workspaces
  piece opens a menu window with this output's windows as icon and title tiles.
- **Environment:** worktree `celestina-CEL-D-022`, opened from `main` at
  `74253a23` and rebased on `8bb89189` (`CEL-D-024`); Rust 1.97.1; nested
  patched niri 26.04 (`v26.04-70-g616541b1`) in the author's session, one
  output, 628 x 672 logical px at scale 1.5 and 942 x 1008 at 1.0 (the host
  sizes the nest's window).
- **Artifact:** release `celestina` built from `dc132b7c`, the final code but
  for one comment (see "Review"), in a private Cargo target. Two captures come from that build
  (`first-window-right-click-1.5.jpg` and `empty-right-click-1.5.jpg`); the
  others come from the build of `d8ec64c7`. Between those two builds,
  `282c8cd9` changed documents and `dc132b7c` changed `src/app.rs`,
  `src/island/mod.rs`, `src/sheet/mission.rs`, a test file and the ledger row.
  Not installed and not deployed.
- **Preview:** the bar and workspaces preview, version 1, mission control M1
  with icon and title tiles, approved by the author on 2026-11-28, private
  artifact, source `cel-d/preview-approved/src25.html` in the sessions' notes.

## Procedure

### Minimized windows in the fork

Read in `NIRI-MELIBEA` at `616541b1` before any edit: `src/ipc/server.rs`
fills the event stream's `Window` list from `Layout::with_windows`, which
walks the tiles of the workspaces and a window being moved. `minimize_window`
takes the window out of the visible layout, and the server publishes it apart
as a `MinimizedWindow`; the window that disappeared from the walk is sent as
`WindowClosed`. A minimized window therefore never reaches the model's window
list, and `mission_rows` filters nothing for it.

### Checks and builds

From `celestina/` at `dc132b7c`:

- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets --locked -- -D warnings`
- `cargo test --workspace --locked`
- `cargo build --release --locked --bin celestina`
- `cargo build --release --locked -p celestina-lock -p celestina-lock-verify`
- `cargo build --release --locked --example fake-mpris-player`
- `cargo build --release --locked --offline --example fake_system_bus`
- `timeout -k 60 2700 sh scripts/smoke.sh --binary <target>/release/celestina --only bar,osd,notify`,
  under `env -i` with a private home, fake `wpctl` and `pactl`, DDC and the
  backlight off and no system bus

From the repository root, with this record and its captures in place:

- `bash scripts/check-architecture-contract.sh`
- `bash scripts/check-documentation-contract.sh`
- `python3 scripts/check-language-contract.py`

### Nest shots

Three passes on 2026-11-29.

1. On the build of `221fcb63`. It found defects 1 to 4; two of its nests used a
   test-only proxy that dropped niri's "no window focused" event so that the
   outline could be drawn. Its captures are replaced.
2. On the build of `d8ec64c7`, with no proxy: the shell talked to the nest's
   niri directly. It found defects 5 to 7. Most of "What the nest showed" comes
   from this pass.
3. On the build of `dc132b7c`, with no proxy: defects 5 and 6 again, and a
   short regression pass. Two nests at scale 1.5, one with the nest profile's
   workspaces and one with five named workspaces, both with a window rule that
   floats the titles used for floating windows. Each was ended with `TERM` to
   its recorded process id once the probe had finished.

The second pass ran four nests, one at a time under the host nest lock, each
through `scripts/dev-session.sh --own-bus --monitor none --once --probe` under
`env -i` with a private home, a guard that refuses the host's display, socket
and bus, fake `wpctl` and `pactl`, DDC and the backlight forced off and no
system bus: scale 1.5 and 1.0 with the nest profile's workspaces, and scale 1.5
and 1.0 with five named workspaces. The third pass used the same script, lock
and isolation.

- **Pointer.** Right clicks, left clicks, motion and the wheel came from the
  sessions' virtual pointer (`zwlr_virtual_pointer_v1`, button `0x111` for
  the right click) into the nested compositor. No test-only path opened the
  menu.
- **Keyboard.** `wtype`, a virtual keyboard, on the nest's display.
- **Windows.** Small GTK 4 programs painted one colour, under the app ids of
  installed applications (`kitty`, `com.anthropic.Claude`, `mpv`, `zen`,
  `gimp`, `vlc`, `org.gnome.DiskUtility`) and one id with no `.desktop` entry.
  Their titles are made up. Floating windows came from niri's
  `move-window-to-floating`, or from a window rule added to the nest's copy of
  the profile.
- **Changes while open.** The screen was captured continuously from the
  instant a command was handed to the window program (which reads it within
  0.1 s), with the pointer still and off the menu, away from the minute
  change.
- **Right click on a resting pointer (third pass).** The probe moved the
  pointer to the piece and left it there. A floating window then opened or
  closed. At least 0.8 s later the probe captured the top 440 logical px about
  every 15 ms for 2 s and made the right click 0.4 s in, away from the minute
  change.
- **Preview.** The CSS and the mission control functions of the approved
  source, drawn in the first pass by a headless Zen (Gecko) with no network at
  1.5 and 1.0, over the nest's wallpaper, with the nest's icons and the
  preview's windows. The title that held a user name reads
  `user@host: ~/CODIGO`; the phone piece is left out. The nest replica uses
  floating windows of the preview's proportions on the named workspaces.

## Result

| Check | Result |
|---|---|
| `cargo fmt --check` | exit 0 |
| `cargo clippy ... -D warnings` | exit 0 |
| `cargo test --workspace --locked` | exit 0, 3289 passed, 0 failed, 2 ignored |
| Release builds | exit 0; one warning in `celestina-wayland` while building the lock (`key_repeat_input` never used), a crate this unit does not touch |
| Architecture, documentation and language guards | exit 0 |
| Four nests of the second pass | each exit 0, shell exit 0 |
| Two nests of the third pass | each probe finished; ended by `TERM` (status 143), so no shell exit status exists; each shell's error output holds one warning, niri closing the connection at the end |
| Smoke, `--only bar,osd,notify` | exit 0, `smoke: OK (only: notify,bar,osd)`; `notify` rest_frames=2 with late=0, `bar` rest_frames=0, `osd` osd_frames=1099 |

### What the nest showed

- **Opening.** A right click with no window on the output opens nothing (for
  the case after a window closes unseen, see "On the final code"). With
  windows it opens one
  row per workspace that holds one, in niri's order, with the number, tiles in
  column order and the floating windows last, the active row marked and the
  count beside the title. Empty workspaces are absent.
  [1.5](2026-11-28-cel-d-022-mission-control/open-1.5.jpg),
  [1.0](2026-11-28-cel-d-022-mission-control/open-1.0.jpg),
  [no window](2026-11-28-cel-d-022-mission-control/no-window-1.5.jpg).
- **Size.** With the preview's eight windows on workspaces 1, 2, 3 and 5 the
  window measures 286 x 452 logical px at 1.5 and at 1.0, the figures the
  layout gives.
- **Focused outline.** With the menu holding the keyboard, niri reported no
  window as focused, and the window that had the focus carried a 1.5 logical
  px `Accent` outline inside its picture: at 1.5 two full device columns and a
  partial third, the pixel outside unchanged; at 1.0 one full and one partial.
  It showed after a right click and after travelling from the list
  ([4x](2026-11-28-cel-d-022-mission-control/focused-outline-4x.png)),
  on a floating window, and it followed niri's focus actions run while the menu
  was open
  ([four states](2026-11-28-cel-d-022-mission-control/focus-follows-1.5.jpg)).
  On an empty focused workspace no tile was outlined and no row marked, both
  when opened there and when switched there while open
  ([four states](2026-11-28-cel-d-022-mission-control/empty-workspace-1.5.jpg)).
- **Hover.** At 1.5 the only pixels that change below the bar are those of
  the picture under the pointer, also when the pointer is on its title. A row's
  number changes nothing.
  [four states](2026-11-28-cel-d-022-mission-control/hover-1.5.jpg).
- **Titles.** No title left its tile, in the settled shots or in the captured
  frames of a window arriving: a long file name, 700 `W`, an empty title (the
  app id is shown) and CJK, Hebrew and emoji set while open.
  [titles](2026-11-28-cel-d-022-mission-control/titles-1.5.jpg),
  [a window arriving](2026-11-28-cel-d-022-mission-control/new-window-frames-1.5.jpg).
- **Changes while open.** Each of these was on screen in the frames taken
  0.35 s and 1.0 s after the action: a new title on a tiled and on a floating
  window
  ([titles](2026-11-28-cel-d-022-mission-control/live-title-1.5.jpg));
  a tiled and a floating window opening, one of two floating windows closing,
  the last floating window closing beside a tiled one, and the last window
  closing, which closed the menu (its exit motion at 0.35 s, no menu at
  1.0 s)
  ([windows](2026-11-28-cel-d-022-mission-control/live-windows-1.5.jpg),
  [exit motion](2026-11-28-cel-d-022-mission-control/last-window-1.5.jpg)).
- **The workspaces list while open.** Its icons followed the same changes in
  the same time: floating and tiled windows opening and closing, and the last
  floating window closing, which leaves the list open with the empty label. The
  list shows no titles, so a new title has nothing to draw there.
  [four changes](2026-11-28-cel-d-022-mission-control/live-list-1.5.jpg).
- **Count and bound.** With 73 windows (60, 6 and 7 on three workspaces) the
  subtitle read `73 ventanas`; workspace 1 showed its 60 tiles, workspace 2
  four of its six and workspace 3 was absent: 64 tiles. With the menu still
  open, closing one window gave 72 and opening two gave 74.
  [1.0](2026-11-28-cel-d-022-mission-control/scroll-1.0.jpg).
- **Clicks.** A click on a floating tile of workspace 5, on another tile's
  title and on a tile of workspace 2 reached by scrolling each focused that
  window in the nest's niri, switched workspace where needed and closed the
  menu. A click on the subtitle, a row's number or the empty part of a row did
  nothing.
- **Keyboard.** After the right click, Tab went tile by tile in the drawn
  order and Shift+Tab back; Return focused the tile's window, switching
  workspace, and closed the menu; Escape closed it. A new title kept the
  keyboard focus on its tile. When the tile holding it closed, Return did
  nothing and the next Tab started at the first tile.
  [ring](2026-11-28-cel-d-022-mission-control/keyboard-1.5.jpg).
- **Toggle and travel.** A second right click closes. From the list a right
  click travels to mission control and a left click travels back, one window
  that changes shape in about 300 ms and never leaves. With no window anywhere
  a right click leaves the open list as it is.
  [both ways](2026-11-28-cel-d-022-mission-control/travel-1.5.jpg).
- **Wrapping.** Seven windows of 1.6 on one workspace make the window 520 wide
  with four tiles and then three.
  [1.0](2026-11-28-cel-d-022-mission-control/wrap-1.0.jpg).
- **Scrolling.** With 73 windows the menu stops 496 logical px tall and the
  wheel scrolls it, subtitle and numbers included. The limit is the bar's
  560 px surface, not the bottom of the 1008 px output.

### On the final code (`dc132b7c`)

- **A first window with the pointer resting.** With no window on the output,
  nothing open and the pointer resting on the piece, a floating window opened.
  No pixel of the bar's strip changed. The first right click without moving
  opened the menu with that window: three trials of three with five named
  workspaces and three of three with two unnamed ones.
  [captures](2026-11-28-cel-d-022-mission-control/first-window-right-click-1.5.jpg).
- **A last window with the pointer resting.** With the menu closed and the
  pointer still on the piece, the only window, a floating one, closed. The
  captured region kept every pixel from 0.4 s before the right click to 1.6 s
  after it: no drop and no menu. Three trials of three in each of the same two
  nests.
  [frames](2026-11-28-cel-d-022-mission-control/empty-right-click-1.5.jpg).
- **The same with other windows present.** On named workspaces, a floating
  window opened with the pointer resting, and the menu's first drawn content
  read `4 ventanas` with its tile. After a second right click closed the menu,
  that window closed and the next menu's first drawn content read
  `3 ventanas` without it.
- **Regression, menu.** The menu opened with four windows on two workspaces. A
  click on the tile of workspace 2 focused that window in the nest's niri,
  switched workspace and closed the menu. A long new title on a tiled window and
  a new title on a floating one were cut inside their tiles in the frame 0.35 s
  after the command. As windows closed one at a time, the count and the rows
  followed; the last one closing took the menu with it (exit motion at 0.35 s,
  no menu at 1.0 s).
- **Regression, bar with nothing open.** On named workspaces, the frame at
  0.35 s showed the dots' mark moved after each of three switches: one with no
  window anywhere, one to a workspace holding a window and one to an empty
  workspace. A first tiled window on an unnamed workspace added a dot, drawn by
  0.3 s. On named workspaces the dots looked the same before and after a tiled
  window opened.

## Defects

### Found in the first pass and fixed

1. **The focused window had no outline.** The menu asks for the keyboard
   (`Exclusive`). niri then counts no window as focused and sends
   `WindowFocusChanged { id: null }`, and the shell read only that flag.
   Fixed in `cf262078`: when no window is focused, the focused workspace's
   active window is marked. Verified above on one output. The nest has one
   output, so the absence of an outline on the other output's menu rests on the
   unit test.
2. **Changes that left the bar's rows alone were not drawn** while the menu was
   open: titles and floating windows, and the menu stayed after its last
   floating window closed. Fixed in `53796083`: an open or waiting list or
   mission control asks for a frame on any change of the model. Verified above
   for both.
3. **The count stopped at 64.** Fixed in `25a66556`: the count is every window
   of the output's workspaces; the tiles stay at 64. Verified above.

### Found in the second pass and fixed

Both came from one cause, which the final review also reported: the Island took
a new niri model only inside a frame, and a floating window opening or closing
with nothing open asks for none, so a right click with the pointer resting read
the old model. `d638a147` asked for a frame when the output gained its first
window or lost its last one, and `d8ec64c7` removed that. `dc132b7c` hands the
Island every model as it arrives and asks for a frame only when what is shown
changes. "On the final code" verifies both.

- **5. The right click did nothing after a first floating window opened
  unseen.** Seen on `d8ec64c7` with named workspaces, three trials of three,
  and with an empty second workspace: neither of two right clicks without
  moving opened the menu.
- **6. A right click started an empty menu.** Seen once on `d8ec64c7`: after
  the last floating window closed unseen, a right click grew a drop from the
  capsule that went back within about 0.4 s.

### Open

- **4. A moved window's tile stays lit.** Parked. With the pointer on a tile,
  moving its window to another workspace leaves the new tile lit and the tile
  now under the pointer unlit until the next pointer event. Seen in the first
  and second passes; not retried on `dc132b7c`.
  [three captures](2026-11-28-cel-d-022-mission-control/moved-window-hover-1.5.jpg).
- **7. The keyboard focus ring crosses the caption.** Waiting for the author's
  decision on its look. The toolkit draws the ring 2 px inside the tile, which
  holds the picture and the caption with no padding, so the ring cuts through
  the caption's icon and the foot of the title. On the focused window's tile it
  runs almost on top of the outline. The approved preview shows no keyboard
  focus on a tile. Seen on `d8ec64c7`; not retried on `dc132b7c`.
  [4x](2026-11-28-cel-d-022-mission-control/keyboard-ring-4x.png).

## Beside the preview

[Preview and nest at 1.5 and 1.0](2026-11-28-cel-d-022-mission-control/preview-and-nest.jpg).
Order, rows, numbers, tile widths, the marked row, the outline's place, the
subtitle and the places across the window match by eye. The differences:

| Difference | Preview | Nest |
|---|---|---|
| Width with these windows | 356 | 286 (the spec computes it; first deviation) |
| Height, and the rows' top edge | 456; 4 px lower | 452 (the spec's 4 px above the subtitle) |
| Cut titles | `cargo t...`, `Zen ...` | `cargo...`, `Zen...` (the cut is one character shorter, or drops the space) |
| Small icons at 14 px | sharp | softer, most visible on the Zen icon |
| Icon corners | clipped to 5 and 3 px | the icon file as it is; no visible change with these icons |
| Focused outline | thinner and dimmer in the browser | 1.5 px of `Accent` |
| Glass | dark, the wallpaper's colour | greyer where the test windows are behind it |

While tiles move to make room, one that changes line slides across its
neighbours for a moment; the preview shows no motion for this.

## Deviations from the preview, decided in the plan

1. The window's width follows the spec, not the preview's fixed 356.
2. Titles are cut at their end, as the preview cuts them.
3. Hover lights the picture only; there is no pressed look.
4. At most 64 tiles; the count is the real total.
5. No keyboard way to open it.

## Limits

- Nest only, with stand-in windows and virtual input. The real session is
  `VAL-CEL-D-022`.
- Not run: a real right click or key in the live session, the author's own
  applications and their icons, touch, AT-SPI, a second output, scale 1.25,
  reduced motion, larger text scales and a minimized window.
- Times while open come from captures at 0.35 and 1.0 s after the command; no
  latency was measured beyond that.
- The right click was made over the dots, not at the piece's edges.
- The third pass ran at scale 1.5 only. It repeated none of the second pass's
  checks beyond those listed under "On the final code".
- The smoke ran the phases `bar`, `osd` and `notify`. The landing runs the full
  smoke (no `--smoke`). No production script ran.

## Review

Final review `CEL-D-022.R`, first round, on `d8ec64c7`: no critical finding,
one important (the stale model, defects 5 and 6) and six minor. `dc132b7c`
fixes the important one and two minor ones: the menu measures titles again only
when the rows change (its unit test checks this; no nest measured it) and the
ledger row lists the missing areas. This record answers a third, that it
described the tree before the fixes. Defect 4 stays parked, as does a minor
finding no nest showed: a lit tile that leaves keeps its held state until the
menu goes. The lack of a keyboard way to open the menu is deviation 5.

Second round, on the fixes of `dc132b7c`: no critical or important finding, two
minor and two nits. A change to any row still measures every title again, at
most 64 of them; the comment on `fit` now says so, in the one source line
changed after the nest and the smoke ran. This record's stale text about the
fixed defects was the other minor finding. Left as they are: the app must ask
`shows_a_change` before `note_model`, and a closed Island marks its bar for
rebuild on every niri event.

## Landing

- **Base revision:** `8bb89189362a047be324575e8b89671815d641eb`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:5b94446ddc91b397f50899ae9aca1adec766f9ccddd7aa07c9b7eb034a896e6d, verification_fingerprint sha256:f469fae527d3d0d88cab1521c14374b34f491379883a72ea33f308ea3ea094c6
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
