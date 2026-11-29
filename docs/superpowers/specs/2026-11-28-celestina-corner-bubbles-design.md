# The corner of minimized windows — design

> The Celestina part of the Melibea design
> `docs/superpowers/specs/2026-11-28-melibea-corner-bubbles-design.md`
> (milestone M13, Drag to bubble), copied by `CEL-TRACKS-DOCS-13` on
> 2026-11-28. The original stays in the Melibea repository and owns the fork's
> and the daemon's parts. [The CEL-D-019
> plan](../plans/2026-11-28-celestina-cel-d-019-plan.md) implements this
> document.

## The author's answers (2026-11-28)

- The design and the plan are approved.
- Decision record 0003 is amended in place by `CEL-D-019`, citing the author's
  request of 2026-11-27 and the approved preview.
- `celestina-style/DESIGN.md` gets a named exception for the corner of
  minimized windows only (blur-only glass, no tint), as a row of STYLE-T1
  landed before `CEL-D-019`. The rest of the shell keeps today's glass.
- `CEL-D-019` lands only after the fork's compositor with M13 is installed
  (done on 2026-11-28: fork `main` `84c63d84`, in effect at the author's next
  login) and the live niri configuration carries the corner's layer rule and
  the `minimize-drop-zone` block, which are the author's edits.

## Purpose

Minimized windows leave the shell's bar and live in the bottom-left corner of
the screen. Dragging a window to that corner minimizes it, exactly as the
minimize bind (`Mod+B` then `N`) does, without the hand leaving the mouse.

The author wants the corner to stay out of the way: at rest it is a small
concave sliver that follows the monitor's corner; it opens only when the
pointer reaches it or a window is being dragged.

## Approved look

Preview, version 9 (look approved 2026-11-27 and 2026-11-28):
<https://claude.ai/artifact/Dz9jPoo1gqZSpGWMTQ8Siy> (source
`/home/toni/CODIGO/previews/2026-11-27-drag-to-bubble/index.html`). Nested
niri captures of the throwaway prototype, 2026-11-28:
`/home/toni/CODIGO/previews/2026-11-27-drag-to-bubble/nest/`. The preview is
the reference for behavior and sizes; the captures are the reference for the
glass.

All sizes are logical pixels. C is the screen's bottom-left vertex.

**At rest: the scale.** The region of the 48 px square at C that lies outside
the circle of radius 48 centred on the square's inner corner: a concave fillet,
about 20 px thick on the diagonal, tapering to nothing along both edges. It is
blurred and filled with `ControlFill`. Shown only while at least one window is
minimized. It draws no frame at rest.

**Open: the radial.** A quarter disc of radius 156 centred on C. Its only
background is the compositor's blur: no tint, no grain, no border. The blur is
full up to radius 94 and fades to nothing at 156. Every minimized window sits
on one arc of radius 120 around C:

| Slot | Angle from the bottom edge | Plate | Icon |
|---|---|---|---|
| main | 45° | 40 px | 28 px |
| ±1 | 64° / 26° | 28 px | 20 px |
| ±2 | 80° / 10° | 28 px | 20 px |

Plates are `ControlFill` discs, as bubbles are today, with the same hover,
pressed and focus states. Over light windows the plates and the scale are
nearly invisible; the author saw this on 2026-11-28 and chose to leave it.

**The wheel scrolls the arc.** The order of the windows never changes. One
wheel step moves every icon one slot along the arc; the icon that reaches 45°
becomes the main one and grows to the main size. The arc is circular: an icon
leaving one end comes back at the other with a fade, never by flying across.
With more than five windows the rest wait beyond the ends, hidden, and enter as
the arc turns. There is no "+N" disc. When it opens, the main one is the most
recently minimized window.

**Opening and closing.** The radial opens when the pointer enters the scale and
closes when the pointer leaves the quarter disc plus a 20 px margin. A click on
any plate restores that window; the restore's anchored transition starts at
that plate's rectangle.

**Dragging a window.** When an interactive move starts, the radial opens by
itself on the output under the pointer and the main slot shows the dragged
window's icon dimmed (45 % opacity); the windows already there shift to the
side slots. Inside the drop zone (radius 200 around C) the dimmed icon
brightens to 85 %. Releasing inside the zone minimizes the window: it travels to
the main slot's rectangle and becomes the main one. Releasing outside the zone
moves the window as today. Leaving the zone before releasing cancels nothing
but the hint. Minimizing happens on release, never on entry.

Motion uses Celestina's tokens: 100, 200 and 350 ms with the `ONE_UI` curve;
reduced motion makes spatial motion instant.

## Goals

- The corner replaces the bar piece.

## Non-goals

- Grouping, pinning or reordering minimized windows.
- A launcher, favourites or running-apps list in the corner. It shows native
  minimized state only.
- Per-output lists. Melibea's projection has no output.
- Keyboard navigation inside the corner. The selector (`Mod+B K`) and the
  restore bind stay the keyboard path.

## Anti-goals

- A shell that decides compositor state. Celestina never minimizes a window
  because of a drop; niri does, and the shell follows the events.

## Constraints

- niri alone owns layout, input, minimization and its animation.
- Decision record 0003 (no dock) needs the amendment above, and
  `celestina-style/DESIGN.md` needs the exception above.
- A unit that touches `celestina/scripts/` is sensitive (three review rounds).
  The nest profile needs a rule for the new namespace.
- Celestina pins `niri-ipc` 26.4.0 from crates.io and skips event variants it
  does not know.

## What the compositor provides

The fork's units M13-A, M13-B and M13-D provide, and the shell relies on:

- Two optional fields of `background-effect {}`: the blurred backdrop is
  multiplied by `1 - smoothstep(falloff-inner, falloff-outer, d)`, with `d` the
  logical distance from the bottom-left corner of the effect's clip geometry
  (the surface geometry when the client set a blur region).
- A top-level `minimize-drop-zone` block, off by default:

  ```kdl
  minimize-drop-zone {
      corner "bottom-left"
      radius 200
      anchor x=65 y=-105 width=40 height=40
  }
  ```

  Releasing a dragged window inside the zone minimizes it; the window travels
  to `anchor`, which is the main slot. The compositor also shrinks and dims the
  dragged window as it nears the corner.
- Three IPC events, sent only while the zone is configured:
  `InteractiveMoveStarted { window, output, in_zone }`,
  `InteractiveMoveChanged { window, output, in_zone }` and
  `InteractiveMoveEnded { window, minimized }`. `output` is the output under the
  pointer; `in_zone` is false whenever a release would not minimize.
- An anchored restore travels from the rectangle the client sends, as the bar
  piece already does with its disc.

## Celestina: the corner surface

A layer surface per output: namespace `celestina-corner` **(call)**, layer
Top, anchored bottom-left, 220×220, exclusive zone -1, no keyboard. It
needs `Anchoring::BottomLeft` in `celestina-wayland` and a public plain path
fill in `celestina-paint`; both exist in the prototype
(`/home/toni/CODIGO/CELESTINA.worktrees/spike-m13-corner`,
`celestina/src/spike_corner.rs`), which also shows the two shapes and their
blur regions as rect bands.

- The layer is Top, the bar's layer, by the author's decision of 2026-11-28:
  a fullscreen window covers the corner, so it neither shows nor takes input
  over a fullscreen game or video. The prototype used Overlay; the look is the
  same.
- At rest the input region and the blur region are the scale's bands. Open,
  the blur region is the quarter disc's bands and the input region is the
  quarter disc plus the 20 px margin.
- With no minimized window and no move, the surface has empty regions and
  draws nothing.
- Blur absent (stock niri, `--no-blur`): the open radial paints the shell's
  opaque glass fallback instead of nothing **(call)**; otherwise it would be
  invisible.
- The list is the one the bar piece reads today. Every output's corner shows
  the same list.
- Restore sends the plate's rectangle in output-local coordinates: the plate's
  rectangle in the surface plus `(0, output_height - 220)`.
- Move events arrive on the niri event stream. Celestina parses the three new
  variants itself, since its pinned `niri-ipc` does not know them. The dimmed
  icon comes from the moved window's `app_id` in the shell's niri model.
- The bar piece `bubbles` is removed from the piece table **(call)**; its id
  in an existing `shell.json` is ignored and logged once, as unknown ids
  already are. `duties.bubbles` keeps its meaning (the Melibea worker) and now
  also gates the corner.
- Accessible names stay as today (`"Restaurar {title}"`). No tooltips.
- The nest profile and the author's live niri config each need the layer rule
  above; the live config also needs the `minimize-drop-zone` block. Both live
  edits are the author's to make or to ask for.

## Left to the builder

- Module layout of the corner in Celestina, and how the carousel's angle is
  animated (the toolkit slides offsets, not sizes; a size change jumps today).
- Test names and where they sit.

## Exit

- In a nested niri: the scale at rest, the radial open with its fading blur and
  the arc scrolling with the wheel, checked against the preview and the nested
  captures.
- Celestina draws no frame at rest with the corner present.
- Author checks in the real session, on three outputs: the drop on each output,
  restore from each corner, and the look over light and dark windows.

## Calls

Made by the writer of the design and approved with it:

1. Namespace `celestina-corner`.
2. Without compositor blur the open radial uses the opaque glass fallback.
3. The bar piece is removed, not kept as an option.
4. The radial follows the output under the pointer during a move.
