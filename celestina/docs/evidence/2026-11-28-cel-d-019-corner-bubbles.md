# Evidence: the corner of minimized windows (CEL-D-019)

- **Date:** 2026-11-28
- **Scope:** `CEL-D-019`, a `milestone` of `celestina:`; sensitive path
  (`celestina/scripts/`). Plan:
  [CEL-D-019](../../../docs/superpowers/plans/2026-11-28-celestina-cel-d-019-plan.md).
  Design:
  [the corner of minimized windows](../../../docs/superpowers/specs/2026-11-28-celestina-corner-bubbles-design.md).
- **Environment:** worktree `celestina-CEL-D-019`, branch
  `unit/celestina/CEL-D-019`, stacked on `unit/suite/CEL-TRACKS-DOCS-13` from
  `origin/main` `cba8ed8f`. Nested niri only; nothing ran in the author's
  session.
- **Artifact:** release binaries built in a private Cargo target outside the
  repository, at the commits each result names; the last code commit is
  `a5593931`. Nothing was deployed.
- **Preview:** drag-to-bubble preview version 9, look approved 2026-11-27 and
  2026-11-28, design 2026-11-28:
  <https://claude.ai/artifact/Dz9jPoo1gqZSpGWMTQ8Siy>.

## Order of the minimized list

The newest minimized window is last. The fork appends to its minimized list
(`hold_removed_tile` pushes) and reports it in that order, and Melibea's
`MinimizedRegistry` appends a newly minimized window and takes the
compositor's order from a snapshot. So the main window on open is the list's
last one.

## Procedure

From `celestina/`, before any edit (the tests) and on each commit the results
name:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Smoke phases, under `env -i` with `CELESTINA_DDC=0`, `CELESTINA_BACKLIGHT=0`
and `timeout -k 60 2700`, one run at a time; the runs differ in the nested
niri (`CELESTINA_NEST_NIRI`):

```sh
sh celestina/scripts/smoke.sh --binary <release binary> --only phone,cutover,bar
```

Nest pictures, with a kit kept outside the repository: nested installed niri
(`v26.04-60-g84c63d84`) started by `dev-session.sh --own-bus --monitor none
--once`, a release binary, a fake Melibea listing five windows, the preview's
wallpaper and a virtual pointer. The drag is a real niri interactive move: a
GTK4 window dragged by its header bar with the virtual pointer. The nested
output is 628x672 logical at scale 1.5 and 942x1008 at scale 1.0.

Guards, from the repository root, with these documents in place:

```sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
```

## Result

### Tests and smoke

- Baseline: exit 0; 3132 passed, 0 failed, 2 ignored.
- At `0a275376` and `1868478e`: format check and Clippy passed; 3194 passed,
  0 failed, 2 ignored.
- At `cc53d757`: format check and Clippy passed; 3209 passed, 0 failed,
  2 ignored.
- At `a5593931`: format check and Clippy passed; 3211 passed, 0 failed,
  2 ignored.

| Binary and scripts | Nested niri | Exit | Phase order |
|---|---|---|---|
| `0a275376` | M13 build, `niri 26.04 (v26.04-50-g6a6534e8)` | 0 | bar, cutover, phone |
| `0a275376` | installed, `niri 26.04 (v26.04-60-g84c63d84)` | 0 | cutover, bar, phone |
| `0a275376` | `/usr/bin/niri`, `niri 26.04 (8ed0da4)` | 0 | bar, cutover, phone |
| `cc53d757` | installed | 0 | bar, phone, cutover |
| `cc53d757` | `/usr/bin/niri` | 0 | cutover, bar, phone |
| `a5593931` | installed | 0 | cutover, bar, phone |

Each `/usr/bin/niri` run printed this line, and no other run did:

```text
>> this niri has no corner falloff or drop zone; the corner's blur has a hard edge and no drag is reported
```

In every run the `phone` phase's metrics run had `rest_frames=0` with the corner
surface listed in Top and its absent run logged `corner: nothing to show`;
`bar` and `cutover` had `rest_frames=0`. From `cc53d757` the phase also asks
for `corner: showing` in the metrics run and fails the absent run on it. The
plan expected the installed niri to print the line above; since 2026-11-28 the
installed niri has M13, so the path that drops the lines was exercised with
`/usr/bin/niri`.

### Nest pictures

- At `a5593931`, [scale 1.5](2026-11-28-cel-d-019/nest-scale-1.5.jpg): rest,
  open, one wheel step, rest and open over a light window, a window before the
  drag, drag outside and inside the zone, just after the drop with the pointer
  still and after the pointer moved.
- At `a5593931`,
  [a drop past the radial](2026-11-28-cel-d-019/nest-drop-outer.jpg), released
  about 190 px from the corner with the pointer left still: inside the zone
  before the release, about 0.4 s after it, and about 2.5 s after it.
- At `0a275376`, the same states at
  [scale 1.0](2026-11-28-cel-d-019/nest-scale-1.0.jpg),
  [corner crops at scale 1.5](2026-11-28-cel-d-019/nest-corner-scale-1.5.jpg)
  (330x330 px) and
  [the radial growing and shrinking](2026-11-28-cel-d-019/nest-radial-growing.jpg),
  frames about 54 ms apart.
- Reference, the nested captures of the approved preview's prototype:
  [rest over the wallpaper](2026-11-28-cel-d-019/reference-rest-wall.png),
  [open over the wallpaper](2026-11-28-cel-d-019/reference-open-wall.png),
  [rest over text](2026-11-28-cel-d-019/reference-rest-text.png),
  [open over text](2026-11-28-cel-d-019/reference-open-text.png).

Observed:

- Rest: the concave scale in the bottom-left corner, like the reference. The
  wallpaper is darker than in the reference because of CEL-D-018's spotlight.
- Open: blur only, fading out, no tint, no border; five plates on the arc. The
  main plate's centre measured on the 1.5 crop is about 84.7 logical px from the
  left edge and from the bottom edge (design: 84.85).
- Wheel: one step (axis 15) moves every icon one slot; the order is unchanged.
- A click on the main plate logged
  `bubbles restore: asked Melibea id=1 window_id=105`. The fake never changes
  its list, so the later `action not confirmed in time` warning is expected.
- Drag: the radial opens by itself with the dragged window's icon dimmed in the
  main slot and the others shifted; the icon is brighter inside the zone; niri
  shrinks the window toward the corner. Releasing inside the zone removed the
  window from `niri msg windows` (minimized). The dropped window's icon stayed
  opaque in the main slot, the radial stayed open with the pointer there and
  closed after it left. Released past the radial, the radial stayed open and
  was closed 2.5 s later.
- Over a light window the plates are nearly invisible; the author accepted this
  on 2026-11-28.
- Plan deviation 3: while the radial grows or shrinks, a stepped hard edge of
  the blur region can be seen for a few frames below 94 px. Verdict: faint,
  about two or three frames; kept as planned. The author judges it live.

### Guards

- `check-architecture-contract.sh`: exit 0.
- `check-language-contract.py`: exit 0 (128 legacy files ratcheted).
- `check-documentation-contract.sh`: exit 0, with `STATUS.md` inside the
  project's reading budget.

### Review

Final review `CEL-D-019.R` by a model other than the implementers', two rounds
of at most three: one Important and eleven Minor findings in the first round,
all fixed but the note on the 4 MiB bound (decision 4); two Minor in the
second, both fixed and checked by the session.

### Size

`git diff --shortstat unit/suite/CEL-TRACKS-DOCS-13...a5593931`: 53 files changed, 5010 insertions(+), 611 deletions(-).

## Decisions and deviations

The author approved the plan's three deviations from the preview on 2026-11-28:
the radial stays 156 px during a drag, it opens when the pointer enters the
scale, and its blur region grows with it. Taken during execution:

1. The plan's test `the_last_window_is_main_on_open` was wrong (the first of
   three windows sits at -2); the plan's own rule and preview version 9 give
   +1, and the rule was implemented.
2. The wheel steps once per 15 px of scroll (the shell's existing
   `scroll_steps`), at most four steps per event, instead of once per event: a
   touchpad would spin the arc.
3. The interface of the plan's Task 6 also handles a changed output (name and
   height), ends a drag when the duty goes off or the link drops, takes a late
   ghost icon from a later niri model and redraws on a text-scale change.
4. Move events are decoded from `serde_json::Value` (the crate has no serde
   derive), and only a line whose outer key names one of the three variants is
   decoded. A niri stream line over 4 MiB still ends the session, a bound that
   applies to every line: the plan's 5 MB output name that "never ends the
   session" holds only under that bound. Past it the session ends with
   `LineTooLong`, the worker publishes `Lost` and the empty model and
   reconnects after 1 s.
5. When niri minimizes a dropped window (`InteractiveMoveEnded` with
   `minimized: true`), the corner that showed the move holds its radial open
   while the window travels to the main slot and becomes the main one, also
   with no list yet (the first window minimized). The hold ends at the first
   pointer event on the corner, which decides as the pointer always does
   (within 176 px the radial stays open, outside or gone it closes), or after
   1200 ms; a pointer sample taken during the move counts as that event, so
   the order of the pointer's enter and niri's event does not matter. It also
   ends when the list empties, the duty goes off, the link drops or another
   move starts. A move that ends without a minimize, or a lost stream, closes
   the radial unless the pointer is known within 176 px and the list is not
   empty. A pointer sample from before the move is forgotten when the move
   starts. Until the list holds the dropped window, its ghost stays the main
   plate, opaque and taking no input, and then becomes the window's plate; it
   goes at the same 1200 ms deadline, with a new move or when the radial
   closes, even if the pointer ended the hold. Nothing animates while either
   waits: the corner asks for one frame at the deadline (a withdrawable
   redraw timer) and takes it back once neither waits. The preview keeps the
   radial open until the pointer moves; a release past the radial gives the
   shell no pointer event, hence the bound.
6. The ledger row's intended change has no plan link, because it becomes the
   commit subject; this record links the plan.
7. The accessible names exist (`Corner::label`), but the shell exposes no
   accessibility tree for this surface. They stay because the design keeps the
   bar piece's names for the plates; the method's comment says so.
8. The Island's own copy of the bubbles state went with the bar piece.
9. `KAPPA` of `celestina-paint` became public instead of being duplicated.
10. An open corner draws again when a shown window's icon or initial changes; a
    move over an output without a corner closes the radial elsewhere; with six
    windows a plate that wraps into the hidden slot slides one slot out and
    fades instead of vanishing; the hover follows a plate that slides under a
    resting pointer; a plate's initial shrinks with the folding plate as an
    icon does; the corner reads `Bubbles::has_windows` for the windows it
    shows; the journal says `corner: showing` once per change as it says
    `corner: nothing to show`, and the `phone` phase asks for it in the metrics
    run and fails the absent run on it; `dev-session.sh` drops what a niri
    refuses in three stages (the drop zone and the corner's falloff, then the
    corner's strength, then the shell's strength), validating after each, and
    names only what it dropped.

## Landing condition

The author's answers in the design, which replace the plan's "Blocks and
conditions": the unit lands only after the fork's niri with M13 is installed
(done on 2026-11-28, in effect at the author's next login) and the live niri
configuration carries the `celestina-corner` layer rule and the
`minimize-drop-zone` block, which are the author's edits
([README](../../README.md#the-corner-in-niris-configuration)), and after the
named exception for the corner in `celestina-style/DESIGN.md` (blur-only
glass, no tint), row STYLE-CORNER-1 of STYLE-T1, has landed: it did, as
`855ccaf9`, after `CEL-TRACKS-DOCS-13` (`d4946e62`), on 2026-11-28. The
runs above used this unit's branch before those two commits were on `main`.

## Limits

- Nothing ran in the author's session, and the full smoke was not run (the
  landing runs it).
- No real wheel or touchpad: 15 px per notch is assumed from niri's default.
- Three outputs were not tried (a nest has one), nor touch, nor AT-SPI (not
  available).
- A fullscreen window over the corner was not tried.
- Reduced motion was checked only by unit tests. Switching `duties.bubbles`
  live was checked only by unit tests of `Corners`; no automated test covers
  the wiring in `App`.
- The fake Melibea does not list the dropped window, so the pictures show its
  ghost in the main slot and not the listed window's plate taking its place;
  unit tests cover that.
- In the pictures only the main plate's centre was measured; the 156 px fade,
  the other plates' sizes and angles were not.

## Follow-up

`VAL-CEL-D-019` in [VALIDATION.md](../../VALIDATION.md).

## Landing

- **Base revision:** `855ccaf998fb6aa0768d986149416d3a9c5e9769`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:fb243fada7e9ee47234ed63cf58cd5bd22f9b1e5b47551e47041de21bd8be231, verification_fingerprint sha256:f469fae527d3d0d88cab1521c14374b34f491379883a72ea33f308ea3ea094c6
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
