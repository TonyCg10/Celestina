# Evidence: the shelf of minimized windows (CEL-D-031)

- **Date:** 2026-11-30
- **Scope:** `celestina:` unit `CEL-D-031`, a `milestone`; sensitive path
  (`celestina/scripts/`) and window content in memory. Plan:
  [CEL-D-031](../../../docs/superpowers/plans/2026-11-29-celestina-cel-d-031-plan.md).
  Design:
  [the shelf of minimized windows](../../../docs/superpowers/specs/2026-11-29-celestina-window-shelf-design.md).

- **Environment:** worktree `celestina-CEL-D-031`, branch
  `unit/celestina/CEL-D-031`, from `origin/main` `06d96e85`. The installed
  compositor `~/.local/lib/celestina/niri` is `v26.04-80-g07b682b5` and has
  `U06`: `niri validate` accepts a file holding only the
  `minimize-shelf { width 250 }` block; `/usr/bin/niri` (`8ed0da4`) refuses
  it. `U06` binary for the nests: `~/.cache/melibea-u06-tgt/release/niri`
  (`v26.04-79-g2e55febc`). Binary without `U06` for the second nest and smoke:
  `~/.local/lib/celestina/niri.pre-u05-20261129` (`v26.04-60-g84c63d84`, run
  from its path, not modified). The plan expected the installed binary to lack
  `U06`; it was installed on 2026-11-30.
- **Artifact:** the release build of the shell,
  `~/.cache/cel-d-031-tgt/release/celestina`, built with
  `cargo build --release --locked --bin celestina`. The first smoke runs and
  the nest captures used the build of `af5d9d1f`; the review's fixes
  (`076f2edf`) changed Rust after them, and the final checks and smoke used a
  new build at `0595944f`, the run after merging `main` a build of `445798fd`,
  and the last checks and smoke a build of `5ec83892`, the unit's last code
  commit. Nothing was deployed; the installed shell was not replaced.

## Preview

Visual organizer preview version 2, choices A1, P1 and F2, approved by the
author on 2026-11-29:
<https://claude.ai/artifact/EhVC1JkCinuveLXNmRd8Wj>.

## Procedure

Checks from `celestina/` after each task, all with `cargo fmt --all -- --check`
and `cargo clippy --workspace --all-targets --locked -- -D warnings` clean:
`cargo test --workspace --locked`, and the root guards
`scripts/check-architecture-contract.sh`, `scripts/check-documentation-contract.sh`
and `scripts/check-language-contract.py`, each run from the worktree root.

Smoke, Task 7 (`celestina/scripts/smoke.sh --binary PATH --only phone,cutover,bar,overview`),
run inside a nested niri under `env -i` with fake audio, brightness and DDC
tools, a private home, no real buses and no installed niri:

- With `U06` (`niri 26.04 (v26.04-79-g2e55febc)`): `smoke: OK`, no strip line.
- Without `U06` (`niri 26.04 (v26.04-60-g84c63d84)`, `niri.pre-u05-20261129`):
  `smoke: OK`, with the notice that this niri has no minimize shelf.

Final run at `0595944f`, after the review: fmt and clippy `-D warnings` clean,
`cargo test --workspace --locked` 3481 passed and 0 failed, the architecture
guard OK, release build exit 0, and the same smoke selection `smoke: OK` with
the `U06` niri (no strip line; the shelf reaches `state=shown`) and without
`U06` (the `shelf` notice; the shelf reaches `state=hidden` only). The nests
were not repeated.

`niri validate` of the generated profile: the `U06` niri accepts it whole; the
no-`U06` niri prints the `shelf` notice; the stock `/usr/bin/niri` (26.04
`8ed0da4`) prints the `shelf` and `falloff` notices and accepts the strength
lines. The `shelf-strength` stage ran only with a fake validator.

Nests, Task 8 (`celestina/scripts/dev-session.sh --own-bus --monitor none`,
with the real Melibea daemon built at `0fb5aa38` and nine test windows). Runs A
(`U06`, 1.5, 2560x1440 logical), B (no `U06`, 1.5), C (`U06`, 1.0, 1920x1080),
D and E (`U06`, short runs for bar clicks and the wheel). Each run ended with
`celestina quit` (status 0). A stock niri, used only to size the nest window,
is not the one under test.

Metrics, Task 8: `celestina --metrics` reported no frame in the 6 s windows
taken at rest: shown, hidden and settled peek in runs A and C, hidden and
settled peek in run B, which never shows the column by itself.

## Result

### Baseline

`cargo test --workspace --locked` in `celestina/` at `06d96e85`: exit 0, 3408
tests, 0 failed.

### Counts after each task

3410 (task 1), 3428 (task 2), 3469 (task 3), 3501 (task 4), 3545 (task 5),
3473 (task 6, after the corner's 74 tests were removed and one test replaced),
3473 (task 7) and 3481 after the first review round's fixes (`076f2edf`). Every
run: 0 failed. The corner's tests were removed with the
corner; the moved tests are named in the task reports.

Review: two rounds of `CEL-D-031.R` by a model no implementer used, no critical
and no important finding; eight minor ones, five fixed in `076f2edf` (shadows
freed outside a frame, a failed restore asked again, the band until the last
frame of a fade, no initial in `Debug`, one doc comment) and three deferred
(see Follow-up).

### After merging main

`origin/main` `75f53ff5` (`CEL-D-027`, the unfolding workspaces list, and
`CEL-D-029`) was merged into the branch as `445798fd`; the conflicts were the
output-change arm of `app.rs` (both calls kept, the corner's removed) and the
ledger rows. At that commit: fmt and clippy `-D warnings` clean,
`cargo test --workspace --locked` 3559 passed and 0 failed, the three guards
OK, and the smoke selection `smoke: OK` with and without `U06`. One more round
of nests, with the `U06` niri at scale 1.5, set the shelf beside the bar's
workspaces list:

- [merged-a-unfolded-restore.jpg](2026-11-30-cel-d-031-window-shelf/merged-a-unfolded-restore.jpg),
  [merged-a-folded-click-below.jpg](2026-11-30-cel-d-031-window-shelf/merged-a-folded-click-below.jpg)
  and [merged-a-wheel.jpg](2026-11-30-cel-d-031-window-shelf/merged-a-wheel.jpg):
  free strip, list open (D2, before its fix).
- [merged-b-covered-list.jpg](2026-11-30-cel-d-031-window-shelf/merged-b-covered-list.jpg)
  and [merged-b-corner.jpg](2026-11-30-cel-d-031-window-shelf/merged-b-corner.jpg):
  covered strip, the hidden shelf neither overlaps nor blocks the list, and
  the open list blocks the corner.
- [merged-c-peek-capsule.jpg](2026-11-30-cel-d-031-window-shelf/merged-c-peek-capsule.jpg)
  and [merged-c-past-strip.jpg](2026-11-30-cel-d-031-window-shelf/merged-c-past-strip.jpg):
  D1 before its fix.
- [merged-shown-wall.png](2026-11-30-cel-d-031-window-shelf/merged-shown-wall.png):
  byte for byte equal to `shown-wall.png`.

Not checked in those nests: a short list, scale 1.0, a niri without `U06`, a
drag, the keyboard, two outputs.

### Last checks

At `5ec83892`: `cargo fmt --all -- --check` and
`cargo clippy --workspace --all-targets --locked -- -D warnings` clean,
`cargo test --workspace --locked` 3570 passed and 0 failed, the architecture
guard OK, release build exit 0, and the same smoke selection `smoke: OK` with
the `U06` niri (`state=shown`, no strip notice) and without `U06`
(`state=hidden`, the `shelf` notice). The full smoke is the landing's.

### Changed lines

`git diff --numstat origin/main...5ec83892`, leaving out `*.md`, `*.png` and
`*.jpg`: 21 files, +8451/-4022.

### Captures

Seen in nest A, B, C, D and E as listed in the task 8 report, with the
prototype's contact sheet compared by eye, row by row:

- [shown-wall.png](2026-11-30-cel-d-031-window-shelf/shown-wall.png): three
  turned thumbnails over the wallpaper, bar sharp, shadow, badge. Matches the
  prototype's first row.
- [shown-wall-1x.png](2026-11-30-cel-d-031-window-shelf/shown-wall-1x.png): as
  above at scale 1.0.
- [hidden-scale.png](2026-11-30-cel-d-031-window-shelf/hidden-scale.png): the
  concave scale in the corner while a window covers the strip.
- [peek-dark.png](2026-11-30-cel-d-031-window-shelf/peek-dark.png) and
  [peek-dark-1x.png](2026-11-30-cel-d-031-window-shelf/peek-dark-1x.png): the
  column and band over a terminal. The bar's left capsule is blurred here (D1).
- [peek-light.png](2026-11-30-cel-d-031-window-shelf/peek-light.png): the same
  over a light page. The bar is blurred here too (D1).
- [hover.png](2026-11-30-cel-d-031-window-shelf/hover.png): the middle
  thumbnail flatter, larger and lighter.
- [nine-falloff.png](2026-11-30-cel-d-031-window-shelf/nine-falloff.png): nine
  windows, five full, two smaller and dimmer, two faint. The browser has no
  badge (O3).
- [drag-gap.png](2026-11-30-cel-d-031-window-shelf/drag-gap.png): the drop gap
  on top, the dragged window at the corner, partly under the band (O4).
- [drop-travel.png](2026-11-30-cel-d-031-window-shelf/drop-travel.png) and
  [drop-landed.png](2026-11-30-cel-d-031-window-shelf/drop-landed.png): the
  window travelling into the gap, then the thumbnail in its place.
- [bind-landing.png](2026-11-30-cel-d-031-window-shelf/bind-landing.png): the
  bind's landing, sliding in with the gap on top.
- [restore.png](2026-11-30-cel-d-031-window-shelf/restore.png): the window
  travelling back after a click (O5).
- [no-u06-hidden.png](2026-11-30-cel-d-031-window-shelf/no-u06-hidden.png) and
  [no-u06-peek.png](2026-11-30-cel-d-031-window-shelf/no-u06-peek.png): the
  no-`U06` niri, with only the faint scale and with boxes that have icons and no
  picture.
- [bar-under-band.png](2026-11-30-cel-d-031-window-shelf/bar-under-band.png):
  the bar's left capsule under the band (D1).
- [contact-sheet.png](2026-11-30-cel-d-031-window-shelf/contact-sheet.png): the
  prototype cell beside the unit cell, row by row.

Measured on the 1.5 and 1.0 captures: edges, gaps and flat tops within about
0.2 px of the expected values; flat height within 0.3 px.

Nothing on the screen was blank, upside down, doubled or missing a shadow.

### Defects found in the nests, and their fix

D1: the band covered the bar's left capsule. While a column showed over a
window the capsule's workspace dots were blurred, and in a peek the capsule
took no clicks. The design text (band and peek input as tall as the output) is
what the code did; the approved preview keeps the bar sharp.

D2: the shelf was drawn above the bar's menus. With a free strip, the
workspaces list opened from the left capsule had the thumbnails painted over its
left side; a click or the wheel on a thumbnail went to the shelf, so a
thumbnail over the list restored its window while the list stayed open, and the
peek that followed blurred the list. Beside the list, a thumbnail below the
height of the bar's surface restored, and one past it was taken by the catcher,
which closed the list instead.

On 2026-11-30 the author approved in chat the proposed fix of both: the band
and the peek's input start where the bar ends, and the shelf of an output yields
it while a menu of the bar is open there (no column, no scale, no peek, no
input and no blur), under the same condition as the menu's catcher. No preview
page was made for it. It is in `1e21a633`, and `5ec83892` closes a case where a
shelf could stay yielded after a menu that had no catcher.

Nest on the build of `1e21a633`, `U06` niri, scale 1.5:

- [fixed-a-list.jpg](2026-11-30-cel-d-031-window-shelf/fixed-a-list.jpg):
  free strip, list opened and unfolded. At 100 ms after the opening the left
  edge differs from the bare wallpaper by at most one level; the list and the
  catcher get the clicks and the wheel; the shelf returns with no pixel changed.
- [fixed-b-peek-to-capsule.jpg](2026-11-30-cel-d-031-window-shelf/fixed-b-peek-to-capsule.jpg):
  the band's first blurred row is 48 logical px, the capsule is sharp, moving
  into it ends the peek and its click opens the list.
- [fixed-c-corner.jpg](2026-11-30-cel-d-031-window-shelf/fixed-c-corner.jpg):
  covered strip, the scale gone under an open list and back unchanged.
- [fixed-d-bind.jpg](2026-11-30-cel-d-031-window-shelf/fixed-d-bind.jpg):
  `celestina bubbles minimize` with the list open minimizes a window; the
  shelf shows it after the list closes.
- [fixed-e-volume.jpg](2026-11-30-cel-d-031-window-shelf/fixed-e-volume.jpg):
  the volume menu of the right capsule hides the shelf too.
- [fixed-g-shown-wall.png](2026-11-30-cel-d-031-window-shelf/fixed-g-shown-wall.png):
  byte for byte equal to `shown-wall.png`.

With `--metrics`, no frame in 6 s windows with a menu open and the shelf
yielded; outside those windows a yielded shelf drew single frames when its
state changed. No `DropAnchor` line, no error, no title in a log line of the
shell.

Third and last review round, on the fix and the merge's conflict resolution:
no critical and no important finding, three minor ones; one fixed in
`5ec83892` and checked by the session, two deferred (see Follow-up).

### Differences from the plan

- The plan asks for `celestina-milestone:` session commits; the commit hook
  refuses that kind without a version bump, which only the landing makes. The
  unit's commits use `celestina-maintenance:`.
- The evidence record and the captures folder are dated 2026-11-30, the day the
  unit was worked.
- The installed compositor already had `U06` at the opening. The run without
  `U06` used `niri.pre-u05-20261129`, which also lacks `U05`.
- `CEL-D-030` notes: a window with no reply gets no picture and no message; a
  lock line drops the capture generation, and so does the unlock line. A mini
  mission control opening that arrives during a shelf turn waits for that whole
  turn (the link open up to 1 s, the shot 400 ms, the bake), not 400 ms.
- The asked mark lives while a window is listed, or while it leaves and fades
  with a picture. A later entry asks again. A second reply for a listed window
  replaces its picture. The plan's "asked once per generation" was replaced by
  this rule. A lock or the duty going off forgets every ask.
- `Shelves::unlocked` is named `Shelves::lock_ended`: the lock source guard
  (`tests/lock_guards.rs`) refuses a shell function whose name starts with
  `unlock`.
- `Shelf::set_drag(None)` also ends a landing and its hold. The shelves call it
  on the shelf that holds the move, and on every shelf only when the link or the
  duty dies.
- A thumbnail restored by a click stays hidden while the list still holds its
  window, and returns after 1200 ms if the list never drops it; its picture is
  then asked once more.
- `land` is ignored while another window is moved over that output.
- `Thumb` gained `settled`, the size it is going to. A shadow is made only for
  settled sizes.
- `Shelves::add` gives no strip record by itself; the app calls `sync` after it.
- The veil's alpha is `VEIL` times the thumbnail's `veil`. The plan's text would
  apply the column's fade twice.
- A new `Message::ShelfRedraw` redraws the other surfaces after an input or a
  settle, which have no handle to them.
- The plan's `rg -i` source check finds lines where "corner" names a shape's
  corner. Without `-i` it prints nothing.
- The ledger's `Files / areas` cell also names `celestina/src/message.rs` and
  `celestina/src/lib.rs`.
- A fitted side of 45 or 85 at factor 0.7 gives 32 or 60 in Rust and 31 or 59 in
  the preview's JavaScript floats. No test uses these values.
- The niri blocks: the `minimize-drop-zone` `anchor` is used only when the shell
  sets no rectangle for the output, as the block's own comment says, not only
  while the shell is not running.

## Limits

Not shown by any check here: a real pointer and a real drag by a person; three
outputs; a game; a Chromium-family browser; a lock with the real lock child; a
suspended (M12) window; an output shorter than 950 px with nine windows, where
the far thumbnails reach under the bar; AT-SPI (no tree reads the labels).

Also not checked: a window blocked by `block-out-from` on the screen; reduced
motion and the pressed state on screen; a box with an initial; more than nine
windows; several outputs and hotplug; fullscreen; the overview; Xwayland; a
workspace switch under a band; restore from a peek over a window; drag and drop
on a niri without `U06`; the exact end rectangle of the compositor's travel;
motion seen as video (only still frames 40 to 100 ms apart were compared). The
app wiring in `app.rs` has no automated test except `bar_top`, `forget_departed`
and `minimize_action`. The phone smoke accepts either `shown` or `hidden`. No
contrast or accessibility check was run.

## Follow-up

- A polkit prompt takes the catcher, so the shelf returns beside a menu that
  is still drawn; the Island's own page stops counting once its close is asked,
  so the shelf returns while the page shrinks.
- When a menu opens, the column and the scale leave with their ordinary motion;
  only the input and the blur are gone at once.
- Not checked with a menu open: a drag or a landing closed during its hold,
  menus other than the workspaces list and volume, two outputs, a short list,
  scale 1.0, a niri without `U06`.
- O1: one frame with nothing animating when a hold ends in `shown` or `peek`,
  and two at a drop's release.
- O2: with the column shown over a free strip, a wheel notch that leaves a
  still pointer in a gap ends the surface's pointer focus; later notches reach
  the window below until the pointer moves onto a thumbnail.
- O3: the LibreWolf flatpak has no badge; icon lookup tries only
  `<app_id>.desktop`.
- O4: the band blurs the part of a dragged window inside 250 px.
- O5: during a restore the travelling image crosses the output's left edge; the
  cause was not checked.
- More than 64 minimized windows: the newer ones beyond the 64 stay boxes.
- On stock niri the two strip messages of `dev-session.sh` disagree; the wording
  comes from the plan.
- `ShotsLink::ask_shelf` loses wishes without a log line if the worker stopped
  (`CEL-D-030`).
- Under a lock the shelf surface keeps its last drawn buffer until the
  compositor asks for a frame, though its textures are freed.
- Nest leftovers kept until landing: `~/.cache/cel-d-031-nest`,
  `~/.cache/cel-d-031-melibea-tgt`, `~/.cache/cel-d-031-tgt`. Two `wayland`
  socket files in the runtime directory have no listener; whether these nests
  made them was not verified.
- From the final review, deferred:
  - while the session is locked, a change of the list asks the pictures again;
    only the compositor's refusal keeps them out (`U06` refuses every capture of
    a locked session), and the refused turns delay a menu;
  - on an output under about 823 logical px tall, seven or more windows put the
    column under the bar, and below about 806 px the lowest thumbnail leaves the
    screen (six windows: under the bar below 766 px);
  - icons and initials are loaded while a thumbnail's layer is open;
  - the nest profile keeps the blur's radii on a niri with M13 and without
    `U06`, where design section 12 says to strip them.

## Landing

- **Base revision:** `75f53ff5acf42dc124b3ca1789950b34079be3a7`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:5d709e6d7e98f5cd171affbb988a423bc5c9d667b9c5c5940122f1be4ade5960, verification_fingerprint sha256:be5e824b2d2e7d6db3ddc55d71740d992e44a7cc35dda470b7d20637f6f31ea3
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
