# Evidence: a workspace unfolds in the workspaces list (CEL-D-027)

- **Date:** 2026-11-29
- **Scope:** `CEL-D-027`; `celestina/src/sheet`, `celestina/src/island`, `celestina/src/tray/card.rs`, `celestina/src/app.rs`, `celestina/src/catcher.rs`, `celestina/crates/celestina-wayland`
- **Environment:** worktree `celestina-CEL-D-027`, first pass at `23c909cb`, second pass at `b2f2e297` and `b021f006`; private target `~/.cache/cel-d-027-tgt`; nested niri 26.04 (own bus, private home, fake `wpctl` and `pactl`, no system bus), output 628x672 logical at scale 1.5 and 942x1008 at 1.0; windows are GTK colour windows, floating, sized to the preview's case
- **Artifact:** the shots in `2026-11-29-cel-d-027-workspace-unfold/`, suffix `-10` (scale 1.0) and `-15` (scale 1.5); the second pass's have the prefix `cel-d-027-r-`
- **Preview:** the workspace unfold preview, version 3, approved by the author on 2026-11-29 (height B, the macOS-like arrangement, the soft blur by distance, the list growing to 70 % of the output); an artifact private to the author

## CEL-D-028

`CEL-D-028` landed on `main` as `64d45c3a` (celestina 1.47.1). Read in this
worktree from `dfe78085`: in `celestina/src/tray/card.rs`,
`pub(crate) fn blur_level(distance: usize) -> f32` gives 0, 0.3, 1.3, 3.3,
then 6.0 from distance 4; `pub(crate) fn row_opacity(distance: usize) -> f32`
gives 1, 0.98, 0.855, 0.73, 0.605, then 0.5 from distance 5;
`blurred_opacity` is gone; `RowBlurs::set_open(open: Option<usize>, count: usize, reduced: bool, now: Instant)`,
`RowBlurs::look(index: usize, now: Instant) -> (f32, f32)` and
`RowBlurs::is_animating(now)` exist. In `celestina/src/sheet/mod.rs`,
`Sheets::reveal_focus(&mut self, now: Instant)` and `OpenSheet::bar_until`
exist. The plan's signatures hold.

## Spike

`CEL-D-027.1` asked whether niri lets the Island's layer surface change
size after it is created. A throwaway patch, never committed, grew the
surface while the list was open and set it back to 560 once the list had
closed. The catcher's input region followed the height the Island had
asked for. The API it used, `SurfaceCtl::set_layer_size`, landed as
`7f0759cc`.

Setup: nested niri 26.04, own bus, private home, one nest at a time. The
nest output was 628x672 logical at scale 1.5 and 942x1008 at 1.0. Each
scale had 20 open and close cycles with two windows, recorded as bursts of
the bar band. It then had 5 cycles with a 13-row list, recorded as bursts
of the whole output. The last step was a left click on the row of
workspace 12, at y 584. Six workspaces never reach y 560: a row is 42 px
and the first starts at y 102, so the 13-row list needs workspaces 1 to 12
with a window each, plus the empty one.

| Criterion | 1.5 | 1.0 |
|---|---|---|
| Request, then configure and geometry at the new height | 52 of 52 within 50 ms; growing: median 1.9 ms, max 8.0 ms; shrinking: max 0.6 ms | 52 of 52 within 50 ms; growing: median 1.5 ms, max 2.5 ms; shrinking: max 1.4 ms |
| Bar band (y 0 to 56) | only the workspaces piece and its open pill changed; no capture without the bar | the same |
| List cut at 560 | 0 captures in 10 full-output bursts | 0 captures |
| Windows and layers | tile sizes and places identical in 75 of 75 snapshots; one `celestina-panel` in 78 of 78 | the same |
| Clicks | the click in the grown area closed the list 25 of 25 times; the row below 560 focused workspace 12 | the same |
| Log and exit | no `WARN`, `ERROR` or panic; exit status 0 | the same |

Verdict: GO at both scales.

![The 13-row list open at 1.5, rows 12 and 13 below 560](2026-11-29-cel-d-027-workspace-unfold/cel-d-027-spike-15-open-b1-grown.jpg)
![The same at 1.0](2026-11-29-cel-d-027-workspace-unfold/cel-d-027-spike-10-open-b1-grown.jpg)
![Closing at 1.5: the bar is whole and the list is not cut](2026-11-29-cel-d-027-workspace-unfold/cel-d-027-spike-15-close-b1-150.jpg)

Limits of the spike:

- Both nest outputs are shorter than 1072, and niri clamps a layer surface
  to its output. The patch therefore asked for the output's own height (672
  and 1008), and a request of 1072 was never sent. The 4K case asks for
  less than its output (at most 70 % of it plus the bar), so it stays
  inside the clamp.
- On the 672 px output the click in the grown area was at (600, 652),
  because (600, 900) is off that output.
- The patch did not test which sheet was open. It grew the surface while the
  Island wanted a catcher, that is, while anything was shown, and the probe
  opened only the list. As a result the surface shrank after the close
  animation, not at the click.
- The catcher's region and the Island's input region were checked only
  through the clicks.
- niri gives no on-screen position for tiled windows, so the exclusive zone
  is proven by unchanged tile sizes and columns, not by positions.
- The cut at 560 was judged by comparing strips just above and below
  y 560, and by looking at a few frames.
- Not checked: two outputs, a change of scale or an unplugged output while
  the surface is grown, the list closing before its configure arrives, and
  the author's real 4K session.

## Procedure

Commands, from `celestina/` with `CARGO_TARGET_DIR=~/.cache/cel-d-027-tgt`:

- `cargo build --release --locked --bin celestina`, `-p celestina-lock -p celestina-lock-verify`, `--example fake-mpris-player`, `--offline --example fake_system_bus`: exit 0.
- `timeout -k 60 2700 sh scripts/smoke.sh --binary ~/.cache/cel-d-027-tgt/release/celestina --only bar,overview` under the kit's `env -i`: `smoke: OK (only: overview,bar)`, exit 0.
- Nest probe, `run.sh 1.0 s10c` and `run.sh 1.5 s15`, one nest at a time: shell, probe and nest exit 0. The probe builds workspace 1 with three floating windows of 1420x1008, 896x976 and 1100x690 (red, green, blue, red focused), workspace 2 with one of 1240x780, workspaces 3 to 6 empty and named so niri keeps them. It drives the pointer and keyboard through a virtual pointer and `wtype` inside the nest only. Bursts are `grim` captures of the list region, 190 to 400 per second.
- Windows 7 to 13 of workspace 1 open while the row is open; workspaces 7 to 12 get one window each.

The shot list, each read after it was taken (scale 1.0 unless noted):

| Shot | File (suffix `-10`) | Seen |
|---|---|---|
| 1. list folded, row 1 unfolded; 4x crops of the count, the card's corners, the pill and the outline | `01-folded-and-unfolded`, `01-crops-4x` | seen |
| 2. hovered picture, keyboard ring on a picture (Tab) | `02-hover-and-keyboard-ring` | seen |
| 3. unfold and fold mid-way | `03-unfold-midway`, `03-fold-midway` | seen |
| 4. row 2 unfolded, far rows blurred | `04-row2-open` | seen |
| 5. seven windows (three lines), thirteen (twelve pictures, count 13) | `05-seven-and-thirteen` | seen |
| 6. click on the picture of workspace 2 | `06-click-a-picture` | seen |
| 7. last window of the open row closed | `07-last-window-closed` | seen |
| 8. 13 workspaces, list at 70 %, scrolled to row 12 | `08-many-workspaces` | seen |
| 9. surface: `layers`, band burst, click outside | `09-surface-open-and-after` | seen |
| 10. tiles show the windows' colours; a window opened with the row open | `01-folded-and-unfolded`, `10-opened-while-open` | seen |

The same set at 1.5 has suffix `-15`.

## Result

The first pass, at `23c909cb`:

- **Arrangement against the preview.** The preview's `macLayout` and the shell's `spread` are the same rule. The preview could not be rendered here (no browser reachable offline), so the comparison is numeric. `pic.py` in the kit is a port of `spread.rs`; on the shot's window sizes it predicts scale 0.2002 and the three pictures at x 42.0, 348.3 and 549.7, widths 284.3, 179.4 and 220.3. The shot's colour areas, which exclude the picture's top strip and white foot, start at x 44, 348 and 550 and are 280, 180 and 220 wide, and the top strip and foot match the predicted heights.
- **Shape.** The list is 780 wide (x 16 to 796), the card 764 wide and 330 tall, 4 px under a header that keeps its look and shows the window count, 3, at its end. The corners are round, the pill holds the icon and the title with an ellipsis on narrow pictures, and the focused window has the 1.5 px accent outline. Hover lightens the picture; the keyboard ring goes around picture and title.
- **Motion.** Unfold: the list widens, the card grows and the pictures arrive blurred; fold reverses it.
- **Blur.** With row 2 open, row 1 is almost sharp; rows 3 to 7 blur more with distance and none is hidden.
- **Many windows.** Seven windows lay out 3, 3, 1. Thirteen windows show twelve pictures and a count of 13.
- **Actions.** A click on the picture of workspace 2 focused workspace 2 and its window and closed the list. With workspace 2 named so it stays, closing its only window while its row was open folded the row, which then showed the empty-workspace label.
- **Height.** At 1.0 the list asks for the room it needs: the surface went 560, 769 (row open), 560 (closed), 712 and 769 as rows opened, 560 after the close; the list stops at 70 % of 1008 and the open row 12 is in view. At 1.5 the 70 % cap (470) fits in the 496 the bar already has, so no request was sent (`layer size asked`: 0).
- **Surface.** Before the open there was one `celestina-panel`; with the list open the `celestina-catcher` was added; after a click in the band outside the list only the panel remained. Over a 1 s burst of the bar band while the row opened, no capture differed from the first one above y 56 (526 frames at 1.0, 505 at 1.5); the close changed only the workspaces piece (x 32 to 180 at 1.0). Tile sizes and columns of every window were identical before, with the list open and after.
- **Log.** No title and no pixel-like value in the shell's log; shell exit 0.

**Defect found and fixed.** After a right click that opened a row, a later right click or Menu key on a row changed the shell's state but drew no frame, so the screen kept the old card until the pointer moved; an Escape then closed the whole list because the row was already folded. The toggle changed the body behind the sheets' revision and asked the app nothing, so the Island owed no frame. Since `385de6d1` the toggle marks the Island stale (the pattern `CEL-D-029` uses for the tray's fold); the test `every_toggle_owes_a_frame` fails without the line and passes with it. The same probe at scale 1.0 before and after the fix, with the pointer still after each click (card region of the list, compared with the folded list):

| Step | Before the fix | After the fix |
|---|---|---|
| 1 right click on row 1 (open) | open | open |
| 2 right click on row 1 (fold) | open | folded |
| 4 right click on row 1 (open) | folded | open |
| 6 right click on row 1 (fold) | open | folded |

The first pass's shots (no `r-` in the name) were taken before the fix, and
that pass nudged the pointer after each right click.

### Second pass, after the review fixes and the merge

Run on 2026-11-30, first at `b2f2e297`, which holds the review fixes and
`origin/main` with `CEL-D-030`, then at `b021f006`, which adds the switch fix
`fe2eb817` and `origin/main` with `CEL-D-029`.

At each of the two commits:

- the four release builds listed under Procedure: exit 0 each;
- `timeout -k 60 2700 sh scripts/smoke.sh --binary ~/.cache/cel-d-027-tgt/release/celestina --only bar,overview` under the kit's `env -i`: `smoke: OK (only: bar,overview)` at `b2f2e297`, `smoke: OK (only: overview,bar)` at `b021f006`, exit 0.

Nest runs: `PROBE=probe-r.sh ... run.sh 1.0 r10` at `b2f2e297` and
`PROBE=probe-r2.sh ... run.sh 1.0 r11` at `b021f006`, each under
`timeout -k 60 2700`: shell, probe and nest exit 0.

Output 942x1008 and the first pass's workspaces: three windows on row 1, one
on row 2, rows 3 to 6 empty. The pointer moved only to reach a row before a
click; nothing nudged it after the last click of a step. Times are from the
start of each burst. The list's extent in a burst is the area that differs
from a shot with the list closed; a list at rest reads one column wider than
it is (241 folded, 781 unfolded).

| Check | Commit | Result | File (prefix `cel-d-027-r-`) |
|---|---|---|---|
| a. row 1: right click opens, folds, opens; Escape folds | `b2f2e297` | seen: each change drawn with the pointer still; the list stays open after Escape | `a-toggle-10` |
| first unfold of a fresh list | `b021f006` | seen: the card grows from nothing and the rows under it move with it | `u-first-unfold-10` |
| b. row 1 open, right click row 2 | `b021f006` | seen: the list 781 columns in all 338 captures and never shorter than before; the new card grows from nothing | `b-switch-fixed-10` |
| b upwards: row 2 open, right click row 1 | `b021f006` | seen: 781 columns in all 310 captures | none |
| c. fold row 1, right click row 2 about 0.3 s later | `b021f006` | seen: the list narrows to 244 columns and grows from there, no step over 32 between captures | `c-late-fold-10` |
| c, again at about 0.13 s | `b021f006` | seen: it narrows to 351 and grows from there, no step over 36 | `c-early-fold-10` |
| d. row 2 about 0.09 s after unfolding row 1 (Menu, four Tabs, Menu), then row 1 again | `b021f006` | seen: row 1 shows its three pictures | `d-switch-back-10` |
| d, again by pointer at about 0.4 s | `b021f006` | seen: the same | `d-switch-back-10` |
| e. very long titles set on two windows of the open row | `b2f2e297` | seen: both pills are cut with an ellipsis and stay within their pictures, at once and after reopening | `e-long-titles-10` |
| f. Menu on row 2, Tab to its picture, Escape; the same from row 1's second picture | `b2f2e297` | seen: the row folds, the ring is on its header, Menu unfolds it again | `f-menu-escape-10` |
| g. folded and row 1 unfolded against the first pass's `s10c` shots | `b2f2e297` | seen: no pixel differs by more than 8 levels in the folded list below the bar or in the open card; the open header differs because the pointer now rests on it | `g-base-10` |

![Row 1 opened, folded, opened and folded with Escape](2026-11-29-cel-d-027-workspace-unfold/cel-d-027-r-a-toggle-10.jpg)
![The first unfold](2026-11-29-cel-d-027-workspace-unfold/cel-d-027-r-u-first-unfold-10.jpg)
![The switch from row 1 to row 2 with the fix](2026-11-29-cel-d-027-workspace-unfold/cel-d-027-r-b-switch-fixed-10.jpg)
![Row 2 opened about 0.3 s into row 1's fold](2026-11-29-cel-d-027-workspace-unfold/cel-d-027-r-c-late-fold-10.jpg)
![Row 2 opened about 0.13 s into row 1's fold](2026-11-29-cel-d-027-workspace-unfold/cel-d-027-r-c-early-fold-10.jpg)
![Two fast switches and the returns to row 1](2026-11-29-cel-d-027-workspace-unfold/cel-d-027-r-d-switch-back-10.jpg)
![Long titles cut in their pills](2026-11-29-cel-d-027-workspace-unfold/cel-d-027-r-e-long-titles-10.jpg)
![Menu, Tab to a picture and Escape](2026-11-29-cel-d-027-workspace-unfold/cel-d-027-r-f-menu-escape-10.jpg)
![The base shots of both passes](2026-11-29-cel-d-027-workspace-unfold/cel-d-027-r-g-base-10.jpg)

**Defect found and fixed: rows crossed during a switch downwards.** At
`b2f2e297`, when the switch went to a row under the open or folding one, the
rows under the clicked row moved up ahead of its header. For about 0.1 s they
were drawn above that header, over it or across the new card: in the capture
at 96 ms below, the label of row 3 is at about y 290 and the header of row 2
at 395. Since `fe2eb817`, while a row is open, a change of the card's height
moves the rows in the same frame, from the first frame of a new card, with no
slide of their own.

![The same switch before the fix](2026-11-29-cel-d-027-workspace-unfold/cel-d-027-r-b-switch-10.jpg)

After the fix, at `b021f006`, no frame looked at shows a row over a header or
over a card. Checked on the nine bursts of `r11` (first unfold; both switches of b;
both of c; each switch of d and each return to row 1), 3385 captures. Each was
cropped to x 16 to 136, y 96 to 620, which holds the row labels, the headers'
left end and the left part of every card down past its lower edge. A capture
was dropped only if no pixel of that crop differed by more than 10 levels
from the last one kept. All 1067 kept frames were looked at, in contact
sheets.

The shell's log of both runs held no window title, no pixel-like value and no
`WARN`, `ERROR` or panic. The second pass ran at scale 1.0 only and did not
repeat the first pass's shots 2 to 10.

## Final checks

On `b021f006` (with `origin/main` at `8788ccdd` merged), from `celestina/`:
`cargo fmt --all -- --check` and
`cargo clippy --workspace --all-targets --locked -- -D warnings` exit 0;
`cargo test --workspace --locked` 3486 passed, 0 failed in three runs in a row.
The three contract guards exit 0. The smoke and the nest results for that
commit are in the second pass above. The full smoke runs at the landing.

On a switch of rows the pressed row's header takes its new place in one frame.
The preview does the same: its `draw` builds the rows again and animates only
the window's size and the new card's height.

## Review

Two rounds. Round 1: no critical, three important and six minor findings; the
three important ones and one minor (the focus lost on a fold) are fixed. Round 2,
on those fixes: all four closed, four minor findings, of which the size jump of
a row changed within its motion is fixed. The nest check after the review found
the rows drawn over the new card on a switch, fixed in `fe2eb817`.

## Follow-up

- A grown list is cut at y 560 as it travels to mission control or leaves for
  another capsule's menu.
- On an output narrower than 780 logical px the unfolded row is cut on the right.
- The height asked of the compositor counts as granted: the catcher can leave a
  band that takes no press until the configure, and the kept height is not
  capped again when the output changes.
- The cap of 64 pictures counts over every row unfolded in one opening; the
  Island's count of asked windows and the worker's can differ.
- No test covers mission control asking a picture again, or a refused reply.
- A late picture of a closed window is kept until the list closes.
- The arrow keys of the preview are not built; Tab moves between pictures.
- A switch of rows with the focus on a picture loses the keyboard focus.
- A fold followed by an unfold of a lower row: the old row's window count fades
  at its old place for about 0.1 s.
- A switch of rows and an Escape within 350 ms: the list takes the young card's
  size in one frame.
- `providers::melibea::tests::a_focused_minimize_is_confirmed_by_the_window_niri_resolved`
  failed in 2 of about 47 runs of the shell's tests: it expects two events in one
  order. The unit does not touch that module.

## Limits

- No live session, no real application pictures (the windows are plain colours), one output only, no touch, no AT-SPI.
- The preview was compared by number, not side by side as images.
- The nest is 628 or 942 px wide, so at 1.5 the 780 px list is cut by the output; the 1.5 shots prove scale and the surface rule, not the full card.
- Windows are floating because the nest cannot hold tiles of 1420x1008; the arrangement depends only on tile sizes.
- Empty workspaces 3 to 6 are named (`3` to `6`) so niri keeps them; unnamed ones disappear.
- The 4K case (list up to 1008, surface up to 1072) was not run; the 1.0 nest checks the same rule at 705.
- Not run: two monitors, a change of scale or an unplugged output with the list open, the list closing before its configure arrives.

## Landing

- **Base revision:** `8788ccdd37f0b9d87058afb204e954ada2c008ee`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:16aeb297b110a975483bfe95f225173c71a9c4eedd51947b049aeed394b7fdd9, verification_fingerprint sha256:f469fae527d3d0d88cab1521c14374b34f491379883a72ea33f308ea3ea094c6
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
