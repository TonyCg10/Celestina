# Evidence: the system load meters and the wifi icon in the bar (CEL-D-021)

- **Date:** 2026-11-29
- **Scope:** `celestina:` unit `CEL-D-021`: the system load and network pieces,
  `View::still` in `celestina-ui`, and the tree's rounded rect in
  `celestina-paint` (the fill fix below).
- **Environment:** worktree `celestina-CEL-D-021`, stacked on `CEL-D-020` at
  `28bf7106`; Rust 1.97.1; nested patched niri 26.04 (`v26.04-60-g84c63d84`)
  in the author's session, at scales 1.5, 1.25 and 1.0, one output.
- **Artifact:** release `celestina` built from `b9e31943` in a private Cargo
  target. Not installed and not deployed.
- **Preview:** the bar and workspaces preview, version 1, S3 and N1, approved by
  the author on 2026-11-28, private artifact, source
  `cel-d/preview-approved/src25.html` in the sessions' notes.

## Procedure

From `celestina/` at `b9e31943`:

- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets --locked -- -D warnings`
- `cargo test --workspace --locked`
- the release builds of `celestina`, `celestina-lock`,
  `celestina-lock-verify`, `fake-mpris-player` and `fake_system_bus`
- under `env -i`, with the toolchain homes passed and DDC and the backlight
  forced off:
  `timeout -k 60 2700 sh scripts/smoke.sh --binary PATH --only bar,osd,notify,glance,connectivity`

Nest shots: three nests, one at a time under the host nest lock, each through
`scripts/dev-session.sh --own-bus --monitor none --once --probe` under
`env -i` with a private home, a guard that refuses the host's display, socket
and bus, fake `wpctl` and `pactl`, a fake tray item and the fake system bus.

- Load: the shell alone ran in a user and mount namespace with generated files
  bind mounted over `/proc/stat` and `/proc/meminfo`, so each shot shows a
  chosen CPU and memory percentage. The host's files were not touched. The
  temperature row of the System page reads the host's sensor.
- Network: the fake NetworkManager serves one connected Wi-Fi at signal 80 and
  one open network. The Wi-Fi off state came from the page's switch against
  that fake.
- Falling load: `grim` captured the load piece in a loop for 16 s while the
  fake load went from 90 / 90 to 10 / 10.
- Preview: the CSS and the piece functions of the approved source, drawn by a
  headless browser at 1.5 and 1.25 with H1 cells, S3 and N1, the three load
  sets of the preview, and its brightness piece left out (the nest forces
  brightness off).

## Result

| Check | Result |
|---|---|
| `cargo fmt --check` | exit 0 |
| `cargo clippy ... -D warnings` | exit 0 |
| `cargo test --workspace --locked` | 3242 passed, 0 failed, 2 ignored |
| Smoke | exit 0, `smoke: OK (only: glance,notify,bar,connectivity,osd)` |

Smoke counts: `glance` rest_frames=1 (both runs), `notify` rest_frames=2 with
late=0, `bar` rest_frames=0, `connectivity` rest_frames=0, `osd`
osd_frames=353.

### What the nest showed

- **The bar.** Two icons with meters and no figure; a connected Wi-Fi draws the
  `wifi` arcs.
  [bar at 1.5](2026-11-28-cel-d-021-meters-wifi/bar-1.5.png).
- **Beside the preview.** Group places, meter size and the three colours match
  by eye. The Bluetooth colour, the power icon and the wallpaper differ
  because the nest's data differs.
  [1.5](2026-11-28-cel-d-021-meters-wifi/preview-and-nest-1.5.jpg),
  [1.25](2026-11-28-cel-d-021-meters-wifi/preview-and-nest-1.25.jpg).
- **Colours.** 79 stays white and 80 turns blue; 86 is blue; 90 and 93 are red;
  each group takes the colour of its own value.
  [six load sets](2026-11-28-cel-d-021-meters-wifi/loads-1.5.png).
- **Ends of the range.** 100 % fills the track. 0 % leaves a one-pixel stub on
  the floor. A fill is laid out in whole logical pixels, so every load from 0
  to about 10 % draws the same stub.
  [meters at 8x](2026-11-28-cel-d-021-meters-wifi/meters-8x.png).
- **A falling load.** The 16 s capture holds 2635 frames, a median of 4.1 ms
  apart, and exactly two distinct images: the state before and the state
  after. No frame shows a fill away from its track's floor.
  [the two images](2026-11-28-cel-d-021-meters-wifi/fall-90-to-10-1.5.png).
- **Menus.** The System menu's subtitle reads the percentages the meters show.
  The network menu's subtitle draws the same arcs as the bar and its rows keep
  their signal bars.
  [1.5](2026-11-28-cel-d-021-meters-wifi/menus-1.5.jpg),
  [1.25](2026-11-28-cel-d-021-meters-wifi/menus-1.25.jpg).
- **Wi-Fi off.** The piece draws the faint `unplug` icon.
  [both states](2026-11-28-cel-d-021-meters-wifi/wifi-states-1.5.png).

### Defect found: the smallest fill at 1.25 and 1.0

The plan asks for sharp 4 px meters with no spike at the rounded ends and no
fill outside the track at fractional scales. The one-logical-pixel stub (loads
from 0 to about 10 %) does not meet this at two scales
([ends at 24x](2026-11-28-cel-d-021-meters-wifi/fill-ends-24x.png)):

- at 1.25 the stub is ragged: two single pixels stand one row above it and the
  pixel at its right end is brighter than its middle;
- at 1.0 one bright pixel stands above its left end, so the stub reads as a
  hook;
- at 1.5 the stub is a straight line.

Fills of two logical pixels and more look clean at 8x; at 24x their rounded
ends carry a faint uneven pixel.

### Cause and fix of the ragged fill

**Cause.** Every box the tree draws (`fill_rounded`, `stroke_rounded` and the
haze's tint and grain in `celestina-paint`'s backend) was built with femtovg's
`rounded_rect`. femtovg 0.27 clamps the radius uniformly (a 4 x 0.84 fill
with radius 2 gets radius 0.42 on both axes), then writes each side as a
line even when its length is zero, which happens whenever a side is twice
the radius: the ends of a meter fill, every pill and every circle. Its path
cache does not merge the repeated point (`add_point` compares with
`points[point_range.end]`, one past the last point). That point has one
zero-length edge, so:

- the contour counts as concave, which gives it a full outward fringe
  instead of half of one, and
- the fringe vertex at that point extrudes twice as far as elsewhere (the
  average of one normal and a zero vector, rescaled by 1 / |m|^2).

At 1.0 and 1.25 a 0.84 px high fill is tessellated into only eight points, so
the doubled extrusion points diagonally, up and out of the left and right
ends: the hook at 1.0 and the pixels above the fill at 1.25. At 1.5 there are
more points, the extrusion is nearly horizontal and the fill reads straight.
The same spikes show at the equator of the workspace dots, the active pill,
the slider handles, the switch knobs and the bar capsules' ends.

The mechanism was reproduced outside the GL stack with a line-by-line copy of
femtovg's `PathCache::new`, `calculate_joins` and convexity test, in the
sessions' notes (`cel-d/sdd/d021/nest-kit/sim2.py`):

| Recipe | Scale | Rect | Repeated points | Convex | Largest extrusion |
|---|---|---|---|---|---|
| femtovg `rounded_rect` | 1.0, 1.25, 1.5 | 4 x 0.84, r 2 | 2 | no | 2.00 x fringe |
| femtovg `rounded_rect` | 1.0, 1.25, 1.5 | 8 x 8, r 4 | 4 | no | 2.00 x fringe |
| `ShapePath::rounded`, marked `Solid` | 1.0 / 1.25 / 1.5 | 4 x 0.84, r 2 | 0 | yes | 1.41 / 1.41 / 1.08 |
| `ShapePath::rounded`, marked `Solid` | 1.0, 1.25, 1.5 | 8 x 8, r 4 | 0 | yes | 1.02 |

The track's clip was not the cause: it is the shader's analytic rounded
scissor and stays unchanged; the spikes went away with the path change alone.

**Fix.** The backend's `rounded` now builds the path with
`ShapePath::rounded` (which leaves out sides under 0.01 px, the CEL-D-013
rule) and marks it `Solid`. `ShapePath` winds clockwise on screen, which
femtovg treats as concave; `Solid` reverses it to femtovg's convex winding,
so a rect that was convex before keeps its half fringe. A radius of zero,
negative or NaN stays femtovg's plain `rect`. Tests in `backend.rs` pin the
femtovg verbs: the tree's path equals `ShapePath::rounded` plus `Solid` for
a short meter fill, a pill, a circle and a card; the short fill has two lines
and four cubics and no line under 0.01 px; a square corner is a plain rect.

**What else changes.** Every tree-drawn rounded rect goes through this path:
boxes with a fill, wash or stroke (`celestina-ui` `paint.rs`), focus rings,
the haze tint and grain, the slider track, fill and handle, the tray pane's
thumb and the corner plates. A rect with no zero-length side is drawn as
before. A pill or a circle loses its spikes and its extra half fringe: a
workspace dot carries 1 to 2 % less ink at each scale. A rect 0.3 px or less
on a side is no longer drawn (`ShapePath`'s rule); no caller lays one out at
rest.

**Captures**, before and after the fix, from the same nest script at 1.0,
1.25 and 1.5 (fake load 2 / 14 and 86 / 41, volume popup open):

- [meters at 20x](2026-11-28-cel-d-021-meters-wifi/meters-before-after-20x.png):
  the hook at 1.0 and the pixels above the 1.25 stub are gone; the stub is
  a flat line at every scale; the single pixel above the 86 % fill at 1.25 is
  gone.
- [workspace dots and pill at 6x](2026-11-28-cel-d-021-meters-wifi/dots-before-after-6x.png):
  the equator nubs are gone.
- [bar capsule end at 6x](2026-11-28-cel-d-021-meters-wifi/capsule-before-after-6x.png):
  the nub at the middle of the left end is gone at 1.0 and 1.25.
- [slider handles and switches at 8x](2026-11-28-cel-d-021-meters-wifi/handles-before-after-8x.png):
  round, with no point at the top, bottom or sides.

The fill fix needs no new preview: it restores the approved look (the
preview's `.meter` fill clipped by its track).

### The capsule at rest and with its menu open

At rest the bar's end capsule is the tree's glass (`fill_rounded`, changed
here); while the System menu hangs from it, the capsule is part of the menu's
path-drawn glass (`drop::shape`, CEL-D-013, not changed). Three nests per build
(`d42724cc` and `b5451b71`), each shot at rest, with the menu dropped by a
click on the piece, and closed again. The edge position was measured along
six scan lines (both ends at mid-height, the top and the bottom at two
places): the summed coverage between the wallpaper outside and the glass
inside, on the same shot. The shot after closing matches the first to 0.00 px.

How far the capsule's edge moves out when the menu opens, device px:

| Scale | Build | Left end | Right end | Top (two lines) | Bottom (two lines) |
|---|---|---|---|---|---|
| 1.0 | before | +0.32 | +0.58 | +0.51, +0.52 | +0.53, +0.48 |
| 1.0 | after | +0.54 | +0.50 | +0.51, +0.52 | +0.53, +0.48 |
| 1.25 | before | +0.40 | +0.49 | +0.54, +0.48 | +0.47, +0.50 |
| 1.25 | after | +0.49 | +0.50 | +0.54, +0.48 | +0.47, +0.50 |
| 1.5 | before | +0.45 | +0.58 | +0.50, +0.49 | +0.49, +0.50 |
| 1.5 | after | +0.49 | +0.54 | +0.49, +0.45 | +0.48, +0.47 |

The menu's glass is the same in both builds (equal to 0.01 px). The tree
capsule's straight sides did not move with the fix (equal to 0.04 px); at the
ends' mid-height it lost the spike (0.22 px at 1.0, 0.09 at 1.25, 0.03 at
1.5). The capsule grew by about half a device px when its menu opened before
the fix, and still does; the fix makes that growth even along the edge
instead of uneven at the ends, and adds none. No code changed for it.
[Left end at 8x](2026-11-28-cel-d-021-meters-wifi/capsule-menu-8x.png).

The half pixel itself predates this unit: the menu path is built
`0.5 / dpr` px inside and still draws half a device px outside the tree's
capsule. It is recorded here, not fixed.

### Seen and not part of this unit

The history bars of the System page slide while their height changes at once,
so for a moment some hang below their graph
([one frame](2026-11-28-cel-d-021-meters-wifi/page-graph-mid-slide-1.5.png)).
`src/island/pages/sysmon.rs` is the same as on `origin/main`.

## Review

One independent round on a different model (high reasoning) over the diff on
top of `CEL-D-020`: no Critical and no Important finding. Fixed here: one stale
comment in `connectivity/network.rs`. Left as found: a still node with children
under a sliding ancestor would carry them twice (the one still node today is a
leaf); a rounded rect of 0.3 px or less on a side now draws nothing (no caller
reaches it at rest); two allocations per rounded box per frame, not measured;
the piece has no accessible label of its own.

## Limits

- Nest only. The loads and the network are fakes; the real session, the real
  monitors and a real Wi-Fi are `VAL-CEL-D-021`.
- The at-rest shot at 1.5 reads memory 13 %, not the preview's 14 %: the first
  fake file rounded the figure down. Both draw a two-pixel fill. The 1.25 and
  1.0 nests used the corrected file.
- A weak signal, a connecting and a disconnected Wi-Fi, a cable and a VPN were
  not shown in the nest; unit tests cover them.
- No `origin/main` build ran beside it. Hit areas were not measured again
  (`CEL-D-020` owns them). Reduced motion, a second output, the real pointer
  and larger text scales were not looked at.
- The full smoke did not run, only the five phases above.
- The fill fix's captures: "before" is the release build of `d42724cc`,
  "after" the release build of `b5451b71`; the nests ran one at a time under
  the host lock, as above. After the fix, under `env -i` as above:
  `smoke.sh --only bar,osd,notify,glance,connectivity` exit 0,
  `smoke: OK (only: glance,osd,notify,bar,connectivity)`; glance
  rest_frames=1 (both runs), notify rest_frames=2 late=0, bar rest_frames=0,
  connectivity rest_frames=0, osd_frames=322.

## Landing

- **Base revision:** `a61984f29146c4adb12d97597c71887d1431827a`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, smoke phases bar,osd,notify,glance,connectivity only; the last landing of the series runs the full smoke, manifest source_fingerprint sha256:0e74e7f7bf925b6694a3bab140084584e69b723a425b806dfededab1041e6d5e, verification_fingerprint sha256:f469fae527d3d0d88cab1521c14374b34f491379883a72ea33f308ea3ea094c6
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
