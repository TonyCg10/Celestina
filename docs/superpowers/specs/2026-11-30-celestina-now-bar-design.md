# The bar's media player as a Now Bar

- **Date:** 2026-11-30
- **Status:** approved by preview by the author on 2026-11-30
- **Entries:** `CEL-D-035` (bar capsule), `CEL-D-036` (menu), `STYLE-ICONS-3` (glyphs)
- **Preview (reference for implementation and review):**
  <https://claude.ai/artifact/14MT8bUQ9QhaB4DYkd5uNg>, version 5; source
  `/home/toni/CODIGO/previews/2026-11-30-now-bar/template-v2.html`. The photo the
  author gave as reference is `referencia-now-bar.jpg` beside it. Version 5 adds
  the dark fill behind the player's name in the menu; the author was told of it
  in the message whose approval covers this design and its plans.

## Intent

The author asked for the bar's media player to look like Samsung's Now Bar,
with waves below and behind the controls, icon and title. Colours are the ones
the tokens already have; extracting colours from the cover is a later unit.

## What the author decided

1. The bar piece is a capsule of its own, directly after the start capsule
   (workspaces, notifications). The Island stays centred.
2. The capsule has the round cover, the title and a play/pause button. No next
   button.
3. The `"Medios"` menu is variant 2: the cover fills the whole window.
4. The wave effect is also the menu's progress bar.

## Calls made by the agent, shown in the preview and not objected to

- Waves are drawn, not driven by the audio signal.
- They move continuously, at most 30 frames per second, only while the shown
  player plays.
- Blue waves (`accent`, `accent_link`, `glyph_device`).
- In the bar, waves stay below the letters (11 px high), so the title keeps
  the contrast of the glass (about 7.5:1 over a white background).
- The menu cover is sharp, under a veil made from `media_scrim`.

## Goals

- The look of the preview at its logical sizes.
- Every control of today stays reachable: previous and next in the menu, a
  middle click on the bar pauses, the overflow button, the player chooser.
- No frame is drawn because of this feature while the player is paused,
  hidden, absent or while reduced motion is on.
- The drawing cost is measured in a nest and recorded.

## Non-goals

Colour extraction from the cover, audio-reactive waves, seeking, a light
scheme, a new setting, changes to the author's `shell.json`.

## Bar capsule (`CEL-D-035`)

Logical px, relative to the capsule.

| Part | Rect | Notes |
|---|---|---|
| Capsule | 282 × 40 | Haze glass, radius 20, clips its content |
| Waves | 0,0 282 × 40 | Behind everything |
| Open area | x 2, y 4, 234 × 32 | Interactive, radius 16; opens the menu |
| Cover | x 6, y 6, 28 × 28 | Round; without a cover a `control_fill` disc with `music` (16) in `text_lo` |
| Title | x 44, width 190, one line | `body` 13, `text`; "Artist - Title", else the player's name; at most 96 graphemes |
| Play/pause | x 242, y 4, 32 × 32 | Round hover and press fills; `media-pause-fill` / `media-play-fill`, 16 |

- Placement: 12 px (`spacing.md`) after the start capsule, or at the 16 px edge
  margin when there is none. It is shown only when its full width fits before
  the centre capsules or the Island; otherwise it is not shown.
- The piece lives there whichever zone of the `bar` table lists `media`. The
  table still decides whether it is shown at all.
- Gestures: primary on the open area opens the menu; primary on the button
  plays or pauses; middle on either plays or pauses; nothing else acts.
- The menu window starts 16 px before the open area and stays inside the
  output.
- Without a shown player there is no capsule.

## Waves

Three layers. For `x` from the left of the wave area, `u` in 0..1 between its
ends and `t` the seconds of motion:

```text
env = sin(pi * u) ^ 0.6
s   = 0.55 + 0.30 sin(2 pi x / l1 + t w + p) + 0.15 sin(2 pi x / l2 - 1.4 t w + 2 p)
y   = base - env * amplitude * level * s
```

| Layer | l1 | l2 | w | p | Colour | Alpha |
|---|---|---|---|---|---|---|
| 1 | 96 | 61 | 1.7 | 0.0 | `accent` | 0.60 |
| 2 | 132 | 83 | -1.2 | 2.1 | `accent_link` | 0.50 |
| 3 | 74 | 49 | 2.3 | 4.2 | `glyph_device` | 0.45 |

- Bar: ends at 8 % and 92 % of the width, base at the bottom edge, amplitude
  11, a 1 px `glyph_device` line from 4 % to 96 % of that span (alpha 0.8
  playing, 0.45 paused).
- `level` is 1 while playing and 0.18 otherwise; it changes over `motion.slow`
  (350 ms). `t` stops while paused and resumes where it was.
- Reduced motion: `level` changes at once and `t` never advances.

## Title marquee

A title wider than its box holds 2 s, then runs left at 30 px/s until its copy,
48 px behind it, reaches the start, and begins again. The right edge fades over
20 px; the left edge too while the text is displaced. It runs only while
playing and returns to the start when paused. A new title starts over. A title
that fits is still and has no fade. Reduced motion: still, cut at the end with
an ellipsis.

## Menu (`CEL-D-036`)

Window 420 wide. With a shown player it has no subtitle row: the card starts at
the window's top edge and is clipped by the window's radius.

| Part | Place (card 420 × 272) |
|---|---|
| Cover | Fills the card |
| Veil | Vertical, black at 0 %: 0.45, 24 %: 0.10, 36 %: 0.15, 54 %: 0.72, 100 %: 0.80 |
| Player chip | x 12, y 12, height 28, padding 10, `scrim` fill, button radius: `music` 16 and the player's name, 13 semibold. The fill keeps it at about 5.6:1 over a white cover, where the veil alone gave about 2:1 |
| `"Más"` | Right 12, top 12, height 28, `scrim` fill |
| Title | x 20, width 380, top 152, `row_title` 15 semibold, marquee |
| Artist | x 20, top 173, 13, `media_progress` |
| Transport | Centred, top 192, gap 20: previous 36, play/pause 44 on `control_hover`, next 36; filled glyphs 22 |
| Progress | x 20..400, bottom 8, height 24: elapsed, waves, length (11, tabular, `media_progress`) |

- Progress: baseline 5 px above the bottom of the 24 px area. A 4 px
  `media_progress_track` line after the position, a 4 px `accent_link` line up
  to it, the waves from the start to the position with amplitude 17, and a
  3 × 12 `media_progress` mark at the position. Read-only, as today.
- Without a cover: a diagonal gradient of `media_artwork_start`, `_mid` (55 %)
  and `_end`, with `music` 48 centred at y 90.
- With two or more players the chooser rows follow the card, 16 px from the
  window's sides and bottom, as today.
- Duty off, bus unavailable and nothing playing keep today's menu: subtitle and
  one note.
- The Island's `"Medios"` page shows the same card at its content width with the
  `md` radius.
- The cover for the card is decoded at 630 × 408, centre cropped; the bar keeps
  the 128 px square.

## Approaches considered

| Choice | Options | Picked |
|---|---|---|
| Surface | pill inside the end capsule; own capsule; menu only | own capsule (author), then also the menu |
| Menu | card under the subtitle; whole window is the cover; low pill card | whole window (author) |
| Motion | continuous 30 fps; 6 s bursts; still | continuous, shown as default |
| Frame source | full-rate frame callbacks; a 33 ms deadline; a separate small surface | the deadline; the small surface only if the measurement fails |

## Cost gate

Measured in a nest with one output and a fake player: shell CPU time and frame
count over 60 s, playing and paused. Pass: playing costs at most 4 % of one core
per output and `cpu_p99` stays under 4 ms; paused draws no frame for this
feature. If playing fails the gate, the frame period goes to 42 ms (24 fps); if
it still fails, the unit stops and the author is asked.

## Left to the builder

Names of internal helpers and how tests are split, within the interfaces the
plans fix.
