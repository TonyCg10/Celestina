# Celestina: plain Backspace repeat, bar hit cells, meter and wifi pieces, and a mini mission control

- **Date:** 2026-11-28
- **Entries:** `CEL-I-019`, `CEL-D-020`, `CEL-D-021` and `CEL-D-022`, on the shell's standing plan `CEL-TRACKS`
- **Approved preview:** the bar and workspaces preview, version 1, approved by the author on 2026-11-28 with hit cells H1, the 32 px pill, system load S3, network N1 and mission control M1; published as a private artifact, its source kept in the sessions' notes as `cel-d/preview-approved/src25.html`
- **Status:** approved by preview; implementation by the four plans named in §8

## 1. Intent

The author asked for four changes on 2026-11-28, with two recordings:

1. Holding Backspace in the launcher should delete as the text box of the
   desktop application he recorded does, with no sweep band.
2. A right click on the workspaces piece should open a small mission control
   with the windows, with thumbnails.
3. The system load piece should use icons, and the network piece should use in
   the bar the icon its menu subtitle shows.
4. Small pieces are hard to hit, and a missed click closes the open menu. Most
   pieces should share one hit area, and wider pieces should keep their own, so
   that a small neighbour neither shrinks nor grows.

## 2. Goals, non-goals, anti-goals

- **Goals:**
  - a held Backspace deletes one character per key repeat;
  - no dead pixel inside a zone capsule;
  - every lone icon piece answers in the same 36 by 40 cell;
  - the system load reads as two icons with meters;
  - one network icon in the bar and in its subtitle;
  - from the workspaces piece, one right click and one left click reach any
    window of the output.
- **Non-goals:**
  - window thumbnails inside the mission control. They need a per-window
    capture in the compositor and a client in the shell, planned separately as
    `CEL-D-023` and a Melibea unit. `CEL-D-022` ships icon and title tiles;
  - the Island capsule and its pages;
  - the gestures of any piece other than the workspaces right click.
- **Anti-goals:**
  - a tooltip;
  - a menu that moves because the hit cells changed;
  - a hit cell that depends on how wide a neighbour is.

## 3. What exists

- The launcher turns a held Backspace into a sweep of 450 ms and then empties
  the query (`CEL-I-014`). Key repeat reaches text fields since `CEL-I-018`.
  In the recording, the other text box deletes one character on the press,
  waits about 290 ms and then deletes one character about every 21 ms, at a
  constant rate: the compositor's key repeat.
- A bar piece answers in its own painted node. Icon pieces are 28 px wide (the
  session piece 26, tray icons and the chevron 32), pieces sit 8 px apart and
  16 px from the capsule's ends, and those pixels answer nothing. With a menu
  open, a press there counts as a press outside and closes it.
- The hover pill and the open pill of `CEL-D-014` take the piece's rect: 40 px
  tall on most pieces, 32 on tray icons.
- The system load piece is one line of text with the CPU and memory
  percentages. `cpu.svg` and `memory-stick.svg` are already in
  `celestina-style/icons`.
- The connected Wi-Fi piece draws four signal bars; its menu subtitle draws
  `wifi.svg`.
- The workspaces piece is one hit target. Its primary click opens the
  workspaces list, its wheel focuses the neighbour, and its right and middle
  clicks do nothing. The window model already holds each window's id, title,
  application icon, workspace, focus, tile size, column and row.

## 4. Held Backspace (`CEL-I-019`)

- A Backspace repeat reaches the query field as any other repeat does and
  deletes one character.
- The sweep leaves the code: its state, its two timings, its wash in the view
  and its tests.
- The clear button and Ctrl+Backspace and Ctrl+Delete stay.
- The selector, the preedit and the fields of polkit and the lock behave as
  they do today.
- `celestina/VALIDATION.md` no longer asks the author to check a sweep.

## 5. Hit cells and the pill (`CEL-D-020`)

These rules apply to the pieces of every zone capsule.

- **Cell.** Each piece answers over the capsule's whole 40 px height and over
  its own width plus half of the gap on each side. The first and the last
  piece also take the capsule's end padding. Cells touch: no pixel inside a
  zone capsule is dead.
- **Lone icon pieces** (network, bluetooth, clipboard, power profile,
  notifications, session, the tray chevron): a 36 px cell. Their icon keeps its
  size.
- **Tray icons:** their icons keep 24 px and sit 2 px further apart than
  today, so each has a 36 px cell. At the ends of a shown tray row the cells
  are 38 and 34 px, because a boundary is the middle of the space between two
  pills. The author's layout hides every tray application, so this rule is the
  design's call.
- **Pieces with text or their own drawing** (system load, volume, brightness,
  phone, media, battery, workspaces): the width they have today plus 4 px on
  each side.
- **Pill.** The hover and open pill is 32 px tall, centred in the capsule, with
  the 12 px radius it has today. Lone icon pills are 28 px wide, tray icon
  pills 32, and the others as wide as the piece today. The pill shows when the
  pointer is anywhere in the cell.
- **Almost nothing moves.** Menu placement (`CEL-D-017`), the drop and the
  open pill measure the pill's horizontal extent, which is today's piece, except
  that the session piece widens from 26 to 28 px and the chevron narrows from 32
  to 28 px. In the author's layout the end capsule ends 2 px narrower.
- Gestures, the Island capsule, the space between capsules and an absent piece
  taking no room stay as they are.

## 6. System load and network (`CEL-D-021`)

- **System load** shows two groups, CPU and memory, 8 px apart. Each group is
  its 18 px icon (`cpu`, `memory-stick`), 4 px, and a vertical meter 4 px wide
  and 14 px tall with radius 2: a `ControlFill` track filled from the bottom to
  the percentage, never less than 6 % of its height.
- Each group takes its own colour from its own value: `TextHi`, `Accent` from
  80 %, `Danger` from 90 %.
- The bar shows no figure. The menu keeps its subtitle with both percentages.
  The sampling and the bar's 10 s cadence do not change.
- **Network:** a connected Wi-Fi shows `wifi` in `TextHi` instead of the signal
  bars. The other states keep their icons, and the rows of the network page keep
  their bars. The bar no longer shows signal strength.

## 7. Mini mission control (`CEL-D-022`)

- **Opening.** A right click anywhere on the workspaces piece opens it as a
  capsule menu window next to the piece, with the drop. A second right click
  closes it. With the workspaces list open, the window travels to the new shape,
  and back with a left click. If no workspace of this output holds a window, the
  right click does nothing.
- **Subtitle.** The `view-grid` icon, the workspaces title and the number of
  windows in caption size, `TextLo`.
- **Rows.** One per workspace of this output that holds a window, in niri's
  order. A row has its workspace number in an 18 px column, `TextLo`, then the
  tiles with 8 px between them, wrapping to a further line when they do not fit.
  Row padding 8, radius 10, 2 px between rows. The active workspace's row has
  the `AccentSoft` fill and `AccentSoftBorder` stroke. A named workspace shows
  its number too (the design's call).
- **Tile.** 64 px tall; as wide as 64 times the window's width over its height,
  rounded, never under 64 and never wider than the row. A window with no size
  counts as 16 by 10. The picture area is a `ControlFill` box of radius 8 with
  the 24 px application icon centred. Under it, 4 px lower, the 14 px icon and
  the title in 11 px, cut at its end with an ellipsis. The focused window's picture area
  has a 1.5 px `Accent` outline. Hover lightens the picture area to
  `ControlHover`.
- **Order.** Columns from left to right, windows of a column from top to
  bottom, floating windows last. Each window is its own tile.
- **Action.** A primary click on a tile focuses the window and closes the menu.
  Rows, numbers and the subtitle take no click.
- **Size.** As wide as its widest row on one line, between 280 and 520 px. As
  tall as its content up to the room under the bar; beyond that it scrolls, as
  other capsule menus do.
- **Changes while open.** Windows and workspaces update in place. When the last
  window goes, the menu closes.
- **Left out.** Minimized windows, windows of other outputs and empty
  workspaces.
- **Later.** `CEL-D-023` draws a thumbnail in the picture area. A tile with no
  thumbnail stays as described here.

The author decided on 2026-10-17 against a per-window capture protocol
([see the desktop](2026-10-17-cel-2-l-see-the-desktop-design.md)). His request
of 2026-11-28 reopens that decision for this menu; `CEL-D-023` records the new
one.

## 8. Units and order

| Unit | Size | Depends on |
|---|---|---|
| `CEL-I-019` | small | nothing |
| `CEL-D-020` | small | nothing |
| `CEL-D-021` | small | `CEL-D-020` |
| `CEL-D-022` | large | `CEL-D-020` |

Each has its plan under `docs/superpowers/plans/`. None needs a new icon.

## 9. Checks

Each unit runs the workspace tests, `clippy` and the three contract guards.
The four units are one series: `CEL-I-019`
lands with `--smoke launcher`, `CEL-D-020` with `--smoke bar,osd,notify`,
`CEL-D-021` with `--smoke bar,osd,notify,glance,connectivity`, and the last to
land runs the full smoke. The bar units capture the bar in a nest for the
author. The author validates each unit in his session.
