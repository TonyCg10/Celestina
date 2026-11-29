# Evidence: the bar's hit cells and the 32 px pill (CEL-D-020)

- **Date:** 2026-11-29
- **Scope:** `CEL-D-020`, a `milestone` of `celestina:`: `celestina/src/bar`,
  `celestina/src/island`, `celestina/src/pieces`,
  `celestina/crates/celestina-ui`, their tests, the ledger row and
  `VAL-CEL-D-020`. Plan:
  `docs/superpowers/plans/2026-11-28-celestina-cel-d-020-plan.md`. Design:
  `docs/superpowers/specs/2026-11-28-celestina-bar-and-workspaces-design.md`,
  §5 and §9. Both are delivered by a documents unit that is not on this branch.
- **Environment:** worktree `celestina-CEL-D-020`, branch
  `unit/celestina/CEL-D-020`, from `origin/main` `d6ebe670`. Nested niri only;
  no verb and no input reached the author's session.
- **Artifact:** release binaries built in a private Cargo target outside the
  repository, at `28bf7106`, the last code commit. Nothing was deployed.
- **Preview:** the bar and workspaces preview, version 1, hit cells H1 and the
  32 px pill, approved by the author on 2026-11-28, a private artifact, source
  `cel-d/preview-approved/src25.html` in the sessions' notes.

## Deviations

From the spec, decided in the plan (the author may overturn them):

1. A boundary between two cells is the middle of the space between their pills.
   A shown tray icon next to another piece therefore has a 38 px cell, and a
   chevron between another piece and a shown tray icon would have 34 px. The
   author's layout hides every tray application.
2. The capsule narrows by 2 px in the author's layout: the session piece gains
   2 px and the chevron loses 4 px.
3. The chevron's attention dot moves from (21, 2) to (17, 2) in its box, which
   keeps its offset from the top-right corner.

From the plan, made during the implementation:

- The bell's unread dot and the clipboard's pause mark stay 2.5 px under the
  capsule's top, where they were (`28bf7106`). Left to the shorter node they
  would have moved 4 px down. As a result both start 1.5 px above the 32 px
  pill.
- The cells skip a node at opacity 0, and the bar syncs the capsules' painted
  extents before the cells. Without either, a tray slide left dead pixels.

## Procedure

From `celestina/`:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked --bin celestina
cargo build --release --locked -p celestina-lock -p celestina-lock-verify
cargo build --release --locked --example fake-mpris-player
cargo build --release --locked --offline --example fake_system_bus
timeout -k 60 2700 sh scripts/smoke.sh --binary <private target>/release/celestina --only bar,osd,notify
```

The smoke ran under `env -i` with `CELESTINA_DDC=0`, `CELESTINA_BACKLIGHT=0`,
fake `wpctl`, `pactl`, `ddcutil` and `brightnessctl` first on `PATH`, and no
host session bus.

Nest pictures used a kit kept outside the repository, derived from the guarded
kit of the earlier bar units: the installed niri (`v26.04-60-g84c63d84`)
started by `dev-session.sh --own-bus --monitor none --once --probe`, the same
`env -i`, `nest_guard` before the helpers that talk to the shell, the
host-wide nest lock, one nest at a time, a private fake system bus, a fake
MPRIS player, fake Magnetita and tray items on the nest's own bus, a system
wallpaper, a virtual pointer and `grim`. The shell took the `bar` table of the
author's `shell.json` and nothing else from it. The nest's compositor profile
kept five named workspaces.

The host sized the nest's window. At scale 1.5 the output was 628 by 672
logical, too narrow for the whole end capsule, so that capsule was shot in
segments of the author's pieces; a segment's geometry is the capsule's, but its
first and last pieces differ. At scale 1.0 the output was 1893 by 2052 and held
the author's whole layout. The preview side of each comparison is the approved
source rendered headless with the nest's wallpaper in place of the preview's.

Guards, from the repository root:

```sh
bash scripts/check-architecture-contract.sh
bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
```

## Result

- **Checks:** `fmt` exit 0, `clippy` exit 0, tests 3234 passed, 0 failed,
  2 ignored. One earlier run under `env -i` failed
  `connectivity::tests::failed_retries_start_no_watcher_and_a_lane_keeps_one_for_life`
  (2391 passed, 1 failed in that test binary, and the run stopped there). The
  test passed three times alone and in the full run above. The unit does not
  touch `connectivity`.
- **Smoke:** exit 0, `smoke: OK (only: notify,bar,osd)`; notify
  `rest_frames=2` (late=0), bar `rest_frames=0`, osd `osd_frames=1332`
- **Guards:** all three exit 0

### The bar at rest

- [The author's layout at scale 1.0](2026-11-28-cel-d-020-hit-cells/bar-author-layout-1.0.png),
  and [with the unread dot and the pause mark](2026-11-28-cel-d-020-hit-cells/bar-author-layout-marks-1.0.png).
  `brightness` is absent (the nest forbids DDC and the backlight) and
  `bubbles` is ignored by the shell.
- Beside the preview at 4x:
  [scale 1.0](2026-11-28-cel-d-020-hit-cells/preview-and-nest-1.0.jpg) and
  [scale 1.5](2026-11-28-cel-d-020-hit-cells/preview-and-nest-1.5.jpg). Pill
  height, radius, the pills' places and the order match by eye. The differences
  seen come from state: the system load's figures (and its width), the network
  and power profile icons, the connected Bluetooth icon, the unread dot and no
  brightness.

### Cells and pill

- [Hover shots at 1.5](2026-11-28-cel-d-020-hit-cells/hover-1.5.jpg): a pill on
  a lone icon, on a text piece, on the nearest piece from a former gap, from the
  top and bottom rows and from both end paddings; none between two capsules.
- The pill measured 32 px tall (rows 18 to 65 of the capture at 1.5, logical 12
  to 44). It measured 28 px wide on lone icons and 32 px on tray icons.
- A pointer sweep, one logical pixel at a time along the capsule's middle row at
  scale 1.0, over the author's layout:

  | Piece | Pointer x that shows its pill | Cell |
  |---|---|---|
  | workspaces | 16 to 113 | 98 |
  | phone | 114 to 182 | 69 |
  | notifications | 183 to 230 | 48 |
  | system load | 1104 to 1267 | 164 |
  | tray chevron | 1268 to 1303 | 36 |
  | network | 1304 to 1339 | 36 |
  | Bluetooth | 1340 to 1375 | 36 |
  | volume | 1376 to 1457 | 82 |
  | clipboard | 1458 to 1493 | 36 |
  | media | 1494 to 1735 | 242 |
  | battery | 1736 to 1792 | 57 |
  | power profile | 1793 to 1828 | 36 |
  | session | 1829 to 1876 | 48 |

  Each capsule's cells touch and every position inside showed a pill. The only
  positions without one were outside the capsules (x 14 to 15, 231 to 233,
  1102 to 1103 and 1877 to 1879).
- The same sweep over segments at 1.5 gave a lone icon 36 px, or 48 px at a
  capsule's end; the top and bottom rows (between the rounded ends) changed
  pieces at the same x as the middle row.
- [Shown tray icons](2026-11-28-cel-d-020-hit-cells/tray-shown-1.5.jpg), a case
  the author's layout does not have: chevron first in the capsule 46 px, an icon
  between tray pieces 36 px, an icon next to network 38 px.
- At rest the surface takes the pointer only on the painted capsule: a point in
  the cell's rect outside a rounded end showed no pill, and a point just inside
  the curve did. The input region is the painted silhouette, which the unit does
  not change. With a menu open the surface takes the pointer everywhere, and a
  press outside the curve at the top-right corner opened the end piece's menu.

### The two marks

[The marks at 8x](2026-11-28-cel-d-020-hit-cells/marks-under-the-pill-8x.jpg),
at rest and with the pill showing: both stick out of the top of the pill. In the
1.5 captures the unread dot reaches about 1.5 logical px above it and the pause
glyph's ink about 1 px (its box starts 1.5 px above). The approved preview
draws neither mark. The author has not seen this.

### The menu drop and the pill

[Frames of an opening and a closing](2026-11-28-cel-d-020-hit-cells/menu-drop-pill-1.5.jpg)
of the volume menu at 1.5. The drop leaves the capsule's bottom edge under the
pill's centre and returns to it. The pill stayed 32 px tall behind the open
piece through every frame of both, and faded after the drop merged back (the
closing press was between two capsules; the pill was gone about 480 ms after
it).

### A press in a former gap

[Presses with a menu open](2026-11-28-cel-d-020-hit-cells/press-in-former-gap-1.5.jpg),
at 1.5, starting from the volume menu: a press in the former gap beside
Bluetooth switched to the Bluetooth menu (the window stayed and travelled).
Presses in the former gap on the network side, on the top row, on the bottom
row, on both end paddings and on the corner each switched to the nearest piece's
menu. A press between two capsules closed the menu. A press in the open piece's
own cell closed it, as a press on its icon does. At 1.0 a press in a former gap
switched from volume to Bluetooth, one at the right end padding opened the
session menu, and one between the capsules closed it.

## Review

One independent round on a different model (high reasoning) over the diff
against `origin/main`: no Critical finding. The one Important finding was the
pass condition of `VAL-CEL-D-020`, which said nothing moved; in the author's
layout the end capsule is anchored on the right, so the pieces between the
chevron and the session sit 2 px to the left and the system load 2 px to the
right. Reworded here, with two stale code comments. Left as found: a hover that
stays on the old piece while pieces move under a resting pointer; the cost of
placing the cells on each pointer event (some tens of tree walks, not measured);
no test of a hidden app being shown again; a cell of no size given to a node
if the capsule's geometry were not finite. A cleanup pass in the controlling
session changed nothing.

## Limits

- Not run: a real pointer on the live session, touch, the deployed shell. They
  are `VAL-CEL-D-020`.
- No build of `origin/main` ran beside this one, so "the icons and the menus sit
  where they did" rests on the tests and the preview, not on a before and after.
- Not driven in the nest: a tray slide, reduced motion, the wheel, the right
  click, a second output, scales other than 1.0 and 1.5, the brightness piece,
  the end capsule whole at 1.5.
- The smoke opens no menu.
- The host's own pointer could move the nest's pointer while the nest's window
  was on screen. At 1.5, some sweep positions, one hover shot, one bare click
  and one 75 s hold showed no pill or no menu. Two of the sweep misses were
  captured with the cursor, which was far from where the kit had put it. The
  other cases were not captured that way; each position or action behaved as
  expected when repeated. A 60 s hold repeated after the lost one kept its pill.
- The final review and the landing have not run.

## Landing

- **Base revision:** `c4d19f0a5ef8513858e76e95723a56d16cb42e44`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, smoke phases bar,osd,notify only; the last landing of the series runs the full smoke, manifest source_fingerprint sha256:aa0c374b105d09512aceb4489c38b935a62690a5122d19b3f985df719757e742, verification_fingerprint sha256:f469fae527d3d0d88cab1521c14374b34f491379883a72ea33f308ea3ea094c6
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
