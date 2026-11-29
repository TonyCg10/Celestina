# Evidence: the capsule keeps its size under its menu (CEL-D-024)

- **Date:** 2026-11-29
- **Scope:** `celestina:` unit `CEL-D-024`: the path conversion in
  `celestina-paint`, the glass geometry and the blur region in
  `celestina/src/sheet` and `celestina/src/island`, one comment in
  `celestina/src/corner`.
- **Environment:** worktree `celestina-CEL-D-024`, opened on the `CEL-D-021`
  branch and rebased onto `main` at `74253a23` after that unit landed; Rust
  1.97.1; nested patched niri in the author's session, one output, scales 1.0,
  1.25 and 1.5.
- **Artifact:** release `celestina` built in a private Cargo target. Not
  installed and not deployed.
- **Preview:** none. The fix restores the approved look: no capsule changes
  size as its menu opens.

## Cause

At rest the bar's tree paints a capsule through `Backend::rounded`, which
marks its contour `Solid`. With a menu the capsule is the first contour of the
glass path, converted by `fv_path` without that mark. `ShapePath` winds
clockwise on screen and femtovg 0.27 builds its anti-alias fringe for the
opposite winding (`src/path/cache.rs`, `calculate_joins` and `expand_fill`):
on a clockwise contour the filled polygon is offset half a buffer px outward
and the whole fringe lies outside it, so the edge sits one buffer px beyond
the geometry. `CEL-D-013` read this as half a px and built the glass
`0.5 / dpr` px inside, which left the measured half px.

## Change

- `fv_path` marks every contour `Solid`; `rounded` is that path.
  Counter-clockwise contours (the corner's two shapes) are left as they are.
- The `0.5 / dpr` inset, its lone-rect exception and the `inset` parameter of
  `liquid::contour` are removed: the glass path is the geometry itself.
- A liquid that reaches the capsule's edge is part of the capsule's outline
  (`liquid::joined`, `ShapePath::rounded_rect_hanging`). The first nest of
  this unit showed why: with the edge in its place, a second contour crossing
  it was anti-aliased over it and left near-black pixels at the drop's root
  in up to 22 captured frames of one open.
- The blur region holds a joined capsule with the bands it has at rest and
  adds what hangs from it (`drop::hanging`). Cut from the glass path, its
  corners held 48 logical px more and the compositor blurred past the edge.
  `BarTree::shapes_without` is removed.
- What else changes size: the joined capsule, drop and window draw half a
  buffer px slimmer per side than before. A window or drop painted as a path
  of its own (its glass fading, or its capsule leaving) draws one buffer px
  slimmer. All of them now match their geometry, as the tree's boxes do.
- The size changes from light to ordinary: the diff passes 150 lines.

## Procedure

From `celestina/`:

- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets --locked -- -D warnings`
- `cargo test --workspace --locked`
- the release builds of the workspace's binaries and examples
- under `env -i`, with the toolchain homes passed and DDC and the backlight
  forced off:
  `timeout -k 60 2700 sh scripts/smoke.sh --binary PATH --only bar,osd,notify`

From the root: `bash scripts/check-architecture-contract.sh`,
`bash scripts/check-documentation-contract.sh` and
`python3 scripts/check-language-contract.py`.

Nest shots: one nest at a time under the host nest lock, each through
`scripts/dev-session.sh --own-bus --monitor none --once --probe` under
`env -i` with a private home, a guard that refuses the host's display, socket
and bus, fake `wpctl`, `pactl`, `ddcutil` and `brightnessctl`, a fake tray
item and the fake system bus. Before is a release of `main` at `74253a23`,
after is a release of this unit. At each scale: the end capsule at rest, with
the System menu open and after it closed, and `grim` in a loop through the
open and the close. The edge is read along six scan lines as summed pixel
coverage; the ring is the largest channel difference within 2 px of the
capsule's outline.

Tests, each seen failing before its change:

- `backend::tests::a_glass_path_contour_reaches_femtovg_as_the_trees_rounded_rect_does`
- `island::tests::drop::the_capsule_silhouette_is_the_same_with_its_menu_open`
  (the glass keeps every step of the capsule's outline on every frame; the
  geometry takes no scale, and the pixels per scale are the nest's to show)
- `island::tests::drop::the_capsules_blur_region_is_the_same_with_its_menu_open`
- `sheet::drop::tests::nothing_crosses_the_capsules_edge_as_a_contour_of_its_own`

Three tests of the removed inset are deleted. femtovg's tessellation is private
to it, so the tests pin the geometry and the calls it receives.

## Result

| Check | Result |
|---|---|
| Format, clippy | exit 0 |
| Workspace tests | exit 0; 3237 passed, 0 failed, 2 ignored |
| `connectivity::tests::failed_retries_start_no_watcher_and_a_lane_keeps_one_for_life` | failed in two earlier workspace runs and once in three runs alone; outside this unit |
| Architecture, documentation and language contracts | exit 0 |
| Smoke, phases bar, osd, notify | exit 0, `smoke: OK (only: notify,bar,osd)`; notify rest_frames=2 late=0, bar rest_frames=0, osd_frames=367 |

Edge, menu open against rest, buffer px (positive is further out):

| Scale | Before | After | Ring before, max and pixels over 3 | Ring after |
|---|---|---|---|---|
| 1.0 | +0.48 to +0.55 | 0.00 | 85/255, 870 | 1/255, 0 |
| 1.25 | +0.47 to +0.50 | -0.05 to +0.01 | 84/255, 1127 | 8/255, 98 |
| 1.5 | +0.45 to +0.54 | -0.04 to +0.05 | 85/255, 1562 | 11/255, 243 |

- After the close the capsule is the one at rest to the pixel, before and
  after the change.
- Every pixel that still differs by more than 3 after the change (98 and 243)
  is one whose centre falls on a logical px boundary, where the grain texture
  of the Haze picks one texel or its neighbour. None at 1.0.
- Near-black pixels in the captured frames, open and close at three scales:
  5 frames before, 3 after, one or two pixels each.

Captures (all read):

- [the capsule's left end at rest and with its menu](2026-11-29-cel-d-024-capsule-growth/capsule-rest-menu-8x.png)
- [the drop at 1.0](2026-11-29-cel-d-024-capsule-growth/drop-1.0.png) and
  [at 1.5](2026-11-29-cel-d-024-capsule-growth/drop-1.5.png), before above
  after

## Limits

- No real session, no real monitor, no wallpaper but the nest's:
  `VAL-CEL-D-024`. The full smoke was not run: the landing runs it.
- Only the end capsule and the System menu were captured. A window painted on
  its own (reduced motion, a capsule leaving) and two drops at once were not.
- Frames are sampled by a capture loop, not every frame of the animation.
- The second review round did not read the merged outline of the hanging
  liquid, written after it; the session checked it with its test and the nest.

## Follow-up

- A liquid on its own starts at the edge the tree paints, so where a capsule
  is fading its root may show a lighter row.
- Samples of the liquid closer than 0.001 px are merged; a thread thinner than
  one buffer px, and a window that overlaps the retracting thread, can still
  put one darker pixel in a frame.
- `drop::shape` and `drop::hanging` both sample the liquid.
- The test of the region's rect count still counts the glass path's bands.

## Landing

- **Base revision:** `74253a23bda8e82e9cc55c2bb59187613a4abe53`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:9b0f2e2ff87f07b1660ee52f56db220c9df1a3e8876a2ab0da8dbcd513628f4b, verification_fingerprint sha256:f469fae527d3d0d88cab1521c14374b34f491379883a72ea33f308ea3ea094c6
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
