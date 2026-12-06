# Suite identity direction: flat graphite, hairline by level

> **Repository copy of 2026-12-06**, added by `CEL-TRACKS-DOCS-33` (see
> [ADR 0014](../../decisions/0014-suite-identity.md)). The original was written in the author's
> workspace. Every path under `/home/toni/CODIGO/`, and every relative path to a `previews/`
> folder (relative to that directory), points into the author's workspace, outside the repository:
> it is not tracked, may move, and is not a link. First-person remarks are the drafting agent's.
> Spanish phrases of the original are paraphrased in English or kept as literals in code spans.

- **Date:** 2026-11-26
- **Status:** approved by the author on 2026-11-26 (a one-word approval), as a direction. Nothing here is
  implemented or planned yet, and §7 lists what must still be checked. Not yet in the repository.
- **Scope:** the visual language of the whole suite, shell and applications. This document fixes the
  direction and lists what it changes in the current contract. It does not split the work into units.
- **Current contract it amends:** `celestina-style/DESIGN.md` and `celestina-style/tokens.toml`.
- **Reference:** the private canvas <https://claude.ai/artifact/Wj1aaKw66FKXgGEfGMGaYJ>, page
  `Inventario`. Its boards are the approved look.
- **Frozen export of that canvas:** `/home/toni/CODIGO/previews/2026-11-26-suite-identity/`, the
  boards and their stylesheet as published on 2026-11-26. The files are sources to read, not pages
  that open on their own. Every number below was read from `desk.css` there. Only the rules reached
  by the classes on the boards' root element count (`mineral notint liso lux ras rv ed e4`); the
  rest of that file is the rejected looks.

| Board | What it shows |
|---|---|
| `Main` | Foundations: the four surface levels, colour, the type scale, radii, icons |
| `InvControles` | Buttons, fields, slider, progress, toggles, checkbox, with their states |
| `InvContenedores` | Rows, window top bar, context menu, dialog, notification, bar capsule, capsule menu, on-screen indicator |
| `InvEscena`, `InvEscenaClaro`, `InvEscenaOscuro` | One full desktop on three of the author's wallpapers |
| `InvShell`, `InvShell2` | Bar, menus, notification, launcher, Island, workspaces, tray, indicator, lock screen |
| `InvFilas` | A row under the pointer in grey and in blue |
| `InvContraste` | Bar and sound menu over the author's whitest wallpaper: as first approved and the three ways out |

## 1. Intent

The author finds today's look flat and poor, made by a developer and not by a designer. The
current contract is One UI adapted to a desktop: near-black surfaces, opaque cards with one quiet
outline, no shadow, matte glass with no edge.

The spike started from "One UI mixed with macOS and some neumorphism" and ended somewhere else. The
author tried relief and light and removed both. What stayed is a flat language whose richness comes
from a lighter translucent material, clearly drawn layers, controls with their own shape, and motion.

## 2. Goals, non-goals, anti-goals

**Goals**

- One language for the shell and every application.
- Every component can be told apart from what it sits on. This was the author's last and firmest
  requirement: without it everything seems to blend together.
- Controls that do not look like stock sliders and switches, while staying conventional to use.
- State shown by a change of icon with motion wherever an icon exists.

**Non-goals**

- No change to shell behaviour. Three capsules, capsule menus that open from their piece, the other
  pieces dimming to 40 %: all as landed.
- No light scheme. Dark only, as today.
- No per-application colour for now (§5.2).

**Anti-goals.** Each of these was built, shown and rejected by the author:

- Relief of any kind: raised keys, sunken wells, inner shadows, top-lit edges on controls.
- Glow, lamps, LED slots, lit marks on buttons (too cyberpunk at first, then too disruptive).
- Light drawn as a line or gradient on a surface (they read as parts separate from the material), and
  later any light at all.
- A stock track-and-thumb slider and a stock sliding switch.
- Anything that reads as Material.

## 3. Constraints

- `DESIGN.md` §9 seals four decisions. This direction keeps the accent, the icon set and the single
  dark scheme, and reopens the typeface. Reopening needs its own decision record (§9 of that file).
- The contrast floors of `DESIGN.md` §7 are meant to stay: 4.5:1 for text, 3:1 for meaningful
  shapes, checked on the painted pair. They collide with the approved material (§7.1).
- Tokens are data: `tokens.toml` generates the QML and Rust token files. A value in this document
  becomes real only as a token.
- The shell paints with its own Rust toolkit and the applications with Qt/QML today. Nothing chosen
  needs more than fills, a 1 px stroke, blur supplied by the compositor, drop shadows and path
  animation.
- Window corner and window shadow are drawn by niri, from the author's own configuration
  (`geometry-corner-radius 14`, `shadow` blocks). They are outside this repository.
- HTML cannot show compositor blur over a real wallpaper. The material values are provisional until
  seen in a nested niri session.

## 4. Approaches considered

**Overall direction.** Three scenes of the same desktop were compared with today's.

1. *`Grafito`*: macOS-like lifted graphite, vibrancy, lit top edges, layered shadows.
2. *`Relieve`*: full neumorphism, one opaque material, raised and sunken.
3. **Chosen: *`Mineral`***: glass shell, graphite windows, relief only on what you touch. The author
   then removed the relief and parked the per-application tint, leaving the graphite material.

**Lighting the flat result.** After relief was dropped the author asked for lighting like macOS
glassmorphism and Windows Mica, plus an idea of our own.

1. *`Vidrio`*: translucent layers with a specular rim.
2. *`Mica`*: opaque base that only takes the wallpaper's colour, even hairlines.
3. *`Luz rasante`* (own, grazing light): one light from above, more light the higher the layer. Chosen first, in a
   diffuse form with no line, then dropped: the author did not much like the diffuse light.

**Edges, with no light.** Without light the layers merged.

1. *Even hairline* on everything.
2. *Hairline by level*: stronger the higher the layer.
3. *Double hairline* (light inside, dark outside) with wider steps between fills.

**Chosen: 2 with the wider steps of 3**, in the author's terms: by level and with more contrast. The dark
outer hairline of 3 is not part of it.

**Controls.** Buttons and fields were compared against macOS, Windows 11, One UI and Material 3
redrawn on the same material. All four mark the main action with one solid accent fill and nothing
else. The author chose a synthesis of them and then asked for it without relief.

## 5. The direction

Everything in this section was chosen by the author unless it is marked as a call of mine.

### 5.1 Material and levels

Four levels. A higher level has a lighter fill and a stronger hairline. The hairline is a plain
1 px stroke of white at the stated alpha, inside the shape, all the way round. No gradient.

| Level | What | Fill | Hairline |
|---|---|---|---|
| 0 | Window | `#101115` at 0.90 over compositor blur | 6.5 % |
| 1 | Card | white at 6.5 % | 7.5 % |
| 2 | Control at rest | white at 13 % (button), 12 % (slider track), 10 % (field), 7 % (segmented plate) | 12 % |
| 2 | Control under the pointer | white at 19 % | 20 % |
| 2 | Control pressed | white at 6 %, scaled to 0.97 | none |
| 3 | Floating: bar capsule, menu, notification, launcher, dialog, indicator | `#1c1e25` at 0.80 over compositor blur | 18 % |

What sits on a level without being one:

- The sidebar and the window's top bar are the window itself: no fill of their own, no hairline.
- A row inside a card has no hairline. Under the pointer it takes white at 5 %; pressed, white at
  10 %; selected, the accent at 20 %. The same holds for the current place in a sidebar.
- The current segment of a segmented control is white at 16 % on its plate.
- The surface roles `Tonal`, `Elevated` and `Panel` of `CelestinaSurface` and `badgeFill` were not
  drawn. They are left to the builder to map onto levels 1 and 2.

Rules:

- State is a move between levels: the pointer raises a control one step, a press drops it below rest.
- No visible grain. Noise kept only to dither banding in a blur is the builder's choice.
- Shadows in the mockups, all black: window `0 28px 70px` at 50 %, bar capsule `0 10px 28px` at 30 %,
  menu, notification, launcher and indicator `0 24px 60px` at 45 %. Cards and controls have none.
  Keeping shadows at all is my call (§7.5).
- A dialog follows today's rule: scrim, no depth shadow.
- Radii: card, menu and dialog 20 (today's `radius.lg`), row 12, field 10. Buttons, the slider, the
  bar capsule and its pieces are full capsules. The mockups drew cards at 18, which breaks the
  concentric rule with 12 px rows inset 8; 20 is my correction. The window corner is §7.6.

### 5.2 Colour

- The accent stays `#3e91ff` and stays the only interactive colour. Ink on it is the token
  `accentInk`.
- Primary text is unchanged. Secondary text stays `#9ba3af` on windows and cards and becomes `#bfc5ce` on
  floating surfaces, so it holds 4.5:1 over a white wallpaper at 0.80 (§7.1).
- The faint tone (`textFaint`) does not hold 4.5:1 on graphite. Merging it into the secondary tone is my
  call; section labels keep their size and tracking.
- A destructive action is a normal button whose label is in the `danger` tone. It is not a red
  fill. The mockups used the coral glyph accent, which today's contract forbids on labels; `danger`
  is my correction and looks nearly the same.
- Selected rows and the current place take the accent at 20 %, as today's `surfaceSelected`.
- `glassHighlight` and any lit edge go away with the light.
- **Per-application mineral tint: parked.** The idea was a faint tint of each window with its
  mineral's colour. For now the author wants no tint. Nine hues were proposed and never
  approved. Nothing in this direction depends on them. Since 2026-12-05 it is weighed again with the
  wallpaper's colours in §5.8.

### 5.8 Colour from the wallpaper (added 2026-12-05)

The author asked on 2026-12-05 to fold his idea of 2026-11-25 (tint the bar pieces' hover and press
fills with the wallpaper's colours) into this identity work, as one complete unit with colour
extraction and a dynamic tint. Nothing here is decided yet; it is the scope the unit must design.

- **What exists:** a preview of the bar pieces only,
  `/home/toni/CODIGO/previews/2026-12-05-tinte-piezas/` (private artifact
  https://claude.ai/artifact/DZD8QqWnieCigJRkTMqUQP), over three of the author's wallpapers. Today the
  pieces fill with white at 10 % on hover and 22 % on press. Three ways to take the colour: A, one tone
  from the mean of the wallpaper behind the capsule (my recommendation); B, each piece the colour right
  behind it; C, the wallpaper's most vivid colour. The tone keeps the hue, fixes lightness at 72 % and
  saturation between 25 % and 70 %; hover at 16 %, pressed and open at 30 %. The author has not chosen.
- **Extraction:** where the colours are read (the shell's wallpaper duty already decodes each output's
  image), how many (one tone per output, or a small palette), when they change (a wallpaper change, a
  per-output wallpaper), and how they reach the applications (a published palette next to the tokens).
- **What the tint may touch:** the neutral washes (control hover and press, row hover, the held
  piece), perhaps the glass tint of floating surfaces and the parked per-application tint. The accent
  `#3e91ff` stays the only interactive colour, which keeps the roadmap's rule against a Material You look: the
  wallpaper colours tint neutral fills, they do not replace the accent or the roles. Whether that line
  holds is the author's call.
- **Contrast:** every tinted fill must keep the contrast floor of §7.1 over the author's 87
  wallpapers, measured as before; a grey or dark wallpaper gives a muted tone, close to today.
- **Order:** this belongs with the token work of §6, so the shell and the applications take the same
  palette at once.

### 5.3 Typography

- **Geist replaces Inter.** Two weights, 400 and 600. This reopens sealed decision 2.
- The size ladder of `tokens.toml` `[type]` is unchanged.
- Geist is OFL, like Inter, and would ship inside the module the same way. Its tabular figures and
  variable axes were not checked.
- Geist Mono is a candidate for the editor and tabular figures. Not decided.

### 5.4 Icons

Lucide at stroke 2, unchanged. The author chose it over a 1.5 stroke.

### 5.5 Controls

**Slider.** A capsule 28 px tall. The accent fill is the handle; there is no thumb at rest. A glyph
sits inside the left end of the fill, and the fill never gets narrower than 30 px, so the glyph
always has fill under it. Under the pointer the capsule grows to 34 px and a white round knob
appears at the end of the fill, as tall as the capsule and with its radius. Where the value can be
muted, the glyph inside is the mute toggle and a muted fill turns grey. A slider with no glyph is
the same capsule without one.

**Toggle.** A toggle is a bare icon button, 34 × 34 with a white 10 % plate only under the pointer,
whose glyph changes with motion. Off is read from the glyph alone. Four were designed:

| Glyph | Change |
|---|---|
| Speaker | The waves fold into the cone one after the other, then the cross is drawn |
| Microphone | A stroke crosses it corner to corner and the body dims to 50 % |
| Bell | It tips 10°, dims to 50 % and is struck through |
| Wi-Fi | The arcs rise 2 px and go from 20 % to full, from the inside out |

The exact keyframes are in the export: `desk.css`, the rules named `ig-*` and `.k-vol`, `.k-mic`,
`.k-bell`, `.k-wifi`.

**Toggle with no icon of its own** (for example a noise-reduction switch). A 44 × 28 capsule that fills
with the accent and draws a check. This is my call (§7.4).

**Buttons.** Capsules. The mockups use 32 px in windows and 28 px inside menus; today's three
densities map onto those and are otherwise kept.

- Normal: level 2 fill.
- Main action: solid accent fill, one per surface. On success it draws a check before its label.
- Cancel: text only, no fill.
- Destructive: normal button, `danger` label.
- Selected (a checked button): the accent at 20 %, as a selected row. My call; it was not drawn.
- Icon button: a 32 px circle, white at 10 % under the pointer.

**Text field.** A flat box, radius 10, 34 px tall. On focus a 2 px accent line fills its lower edge
from left to right. An error keeps that line in the danger colour and shows a message below.

**Search field.** Stays a pill, as today. The launcher's field was drawn as a box by mistake and
follows the pill.

**Drawn by me to complete the inventory, not discussed with the author:** keyboard focus ring (2 px
light accent, outside the control), checkbox, progress bar, usage bars, dialog, context menu,
disabled field, muted slider, segmented control in the new material.

### 5.6 Shell

- Three capsules, as today. A continuous bar and an Island-only bar were shown and not chosen.
- Bar, menus, notification, launcher, Island, workspaces list, tray list, on-screen indicator and
  lock screen are drawn on the base in `InvShell` and `InvShell2`.
- The indicator's position, the lock screen's layout and the tray entries in those boards are
  placeholders. They were not checked against the shell's code.
- `DESIGN.md` §5.2 and §5.3 still describe the membrane and the `ContextualVeil` and
  `ContentSurface` strengths of the removed Qt shell. The Rust shell has no membrane. Those passages
  are stale and this direction replaces them with level 3.

### 5.7 Motion

- The standard curve and the existing duration ladder: `fast` 100 for the press, `normal` 200 for
  fills and the field's focus line, `slow` 350 as the ceiling for a glyph change. The mockups ran
  glyph changes at about 300 ms; snapping to the ladder is my call.
- Reduced motion was not mocked. The existing rule holds: spatial and scale motion becomes instant.

## 6. What this changes in the contract

This is the list of places a later unit will have to touch. It is not a plan.

**`DESIGN.md`**

| Section | Change |
|---|---|
| Header, §1 | The language is no longer "One UI 8.5 adapted" |
| §2 | Shape, palette and glass reference values |
| §5.2 | The elevation table: four levels with fill and hairline, in place of L0–L3 and the two shell rows |
| §5.3 | The Haze recipe and the stale membrane text |
| §5.4, §9 | Inter becomes Geist; a decision record reopens sealed decision 2 |
| §5.6 | An owned way to animate the strokes of a glyph; today a glyph is one flat stroke colour |
| §6.1 | `CelestinaSlider` (new anatomy), `CelestinaSwitch` (replaced by the icon toggle and the check capsule), `CelestinaButton` (capsule), `CelestinaTextField` (focus line) |
| §7 | Hover and press are described as level changes; the two families (controls and content) share one grey hover |

**`tokens.toml`**

| Table | Keys affected |
|---|---|
| `[scheme.dark]` | `canvas`, `card`, `divider`, `controlFill`, `controlHover`, `controlPressed`, `inputFill`, `inputFillFocus`, `inputBorder`, `contentHover`, `pressedWash`, `pillFill`, `glassTint`, `compositorGlassTint`, `compositorGlassFallback`, `panelTint`, `glassHighlight`, `shadow`, plus new hairline roles per level |
| `[haze]`, `[glass]` | `grain`, `tint`, `contentStrength`, `veilStrength`, `canvasNoiseOpacity` |
| `[shadow]` | The floating and window shadows |
| `[radius]` | `button`; `window` only if §7.6 says so |
| `[size]`, `[control]` | Button and field heights; the slider metrics; the switch metrics go away |
| `[type]` | The family (held outside this file today) |

Guards that follow: the contrast contract (§7.1) and the radius contract.

## 7. Open before anything is planned

The first three were the author's to decide and are settled. The rest need a check, or are calls of mine waiting for
a yes.

1. **The approved floating material fails the contrast floor, on real wallpapers too.** The author
   chose on 2026-11-26 to measure the floor over real wallpapers rather than over pure white. The
   measurement (`previews/2026-11-26-suite-identity/contrast.py`, the 87 files of
   the author's wallpaper folder, a Gaussian blur standing in for niri's, the brightest 0.5 % of each region)
   gives the same verdict, because some of those wallpapers are white where the bar and menus sit.

   | Surface | Primary text | Secondary text (`textMuted`) |
   |---|---|---|
   | Capsule at 0.72 | passes on all 87, worst 6.2:1 | fails on 33 to 40, worst 2.6:1 |
   | Menu at 0.78 | passes on all 87, worst 7.7:1 | fails on 50 to 57, worst 3.2:1 |
   | Window at 0.86 | passes on all 87, worst 12:1 | passes on all 87, worst 5.0:1 |

   The range is the dense and the soft blur profile. Windows are fine. For floating surfaces,
   secondary text needs the tint at 0.88, which is today's density. The alternatives are a lighter
   secondary tone on floating surfaces (at 0.80 it must be about `#bbbbbb` or lighter, against
   today's `#9ba3af`), or no secondary tone there at all.

   **Chosen by the author on 2026-11-26, after seeing the four on a board (`InvContraste`): floating
   surfaces at 0.80 with secondary text at `#bfc5ce`.** §5.1 and §5.2 carry it. The capsule was at 0.72
   and menus at 0.78 in every earlier board. Still to do: run it through the real guard and decide
   whether the guard keeps pure white as its extreme.

   The same run shows `textFaint` (`#78818e`) below 4.5:1 on every one of these surfaces, opaque
   included: the graphite is lighter than today's near-black. The faint tone has to be lightened or
   merged into the secondary one.

   This is an estimate. It is not the compositor's blur and it was not run through the guard.
2. **The new controls are built in Rust only.** Decided by the author on 2026-11-26. The Qt/QML
   applications get the new tokens (material, colour, type) and keep their present controls until
   each one is ported, as the roadmap already plans. Until then an application will show the new
   material with the old slider and switch.
3. **Content hover is grey.** Decided by the author on 2026-11-26 on board `InvFilas`: a row under the
   pointer takes white at 5 %, a pressed row white at 10 %, a selected row the accent at 20 %. Blue
   then means selected and nothing else. This replaces the rule of `DESIGN.md` §7 that content never
   turns grey, and retires `contentHover` and `pressedWash` as accent washes.
4. **The check capsule** for toggles without an icon (§5.5) has no explicit approval.
5. **Shadows.** Today the shell's capsules and menus are shadowless and windows get whatever niri
   draws. The mockups add shadows to both. A shadow under a layer-shell surface also needs room
   around it in the surface and in the blur region.
6. **Window corner.** The mockups use 18; niri's configuration says 14.
7. **Nothing was seen in the real stack.** The material, the hairline strengths and the steps
   between levels must be checked in nested niri over real wallpapers, above all a bright one.
8. **Level 1 on level 0** differs by a few percent plus a 7.5 % hairline. That may not meet 3:1
   where the boundary carries meaning, such as a field.
9. **The slider's pending mark and the media seek bar.** `CelestinaSlider` shows a requested but
   unconfirmed position today. Neither that mark nor a seek bar was drawn in the new anatomy.
10. **Media light.** The `[ambient]` tokens and the canvas backdrop gradient were not discussed.
    "No light" was said about surfaces and controls. Assume they stay until asked.
11. **Press feedback.** Today a press is a scale to 0.96; the mockups use 0.97 plus a darker fill.
12. **The pieces listed as mine in §5.5**, and the corrections marked as mine in §5.1, §5.2 and §5.7.
13. **Reduced motion**, and the animation of every toggle beyond the four designed.

## 8. Left to the builder

- How the hairline is drawn in each stack. In the mockups it is a masked ring; any 1 px inner
  stroke at the stated alpha is equivalent.
- The exact tint of the two translucent bases, once §7.1 is settled.
- Token names for the new roles, and the mapping of the surface roles not drawn (§5.1).
- The order of migration across the shell and the applications.

## 9. Next

Nothing beyond steps 2 and 3 should be planned until §7 is closed.

1. The author approves or corrects this document.
2. A throwaway prototype in nested niri answers §7.5 to §7.8.
3. A decision record reopens the typeface.
4. Only then, plans per unit. Since 2026-12-05 the identity is planned as one complete unit that
   includes the wallpaper colour of §5.8 (extraction, dynamic tint), not as separate entries.

## 10. First prototype in nested niri (2026-11-26)

A throwaway worktree (`unit/celestina/PROTO-IDENTITY`, never to land) changed only the shell's
material: glass tint `#1c1e25` at 0.80, no grain, a 1 px inner hairline at 18 %, secondary and faint
text at `#bfc5ce`, the control fills of §5.1. The patch, the runner and 15 screenshots are in
`previews/2026-11-26-suite-identity/niri/`: bar at rest, Island, a notification, the notification
list and the launcher, over three of the author's wallpapers, at 1920 × 1080 logical on his second
monitor, every duty off but the wallpaper.

Contrast read from those screenshots, in an empty part of each surface, against its brightest 0.5 %:

| Wallpaper | Surface | Primary text | Secondary `#bfc5ce` | Old secondary `#9ba3af` |
|---|---|---|---|---|
| Whitest | Capsule, Island menu | 8.2:1 | 5.0:1 | 3.4:1 |
| Whitest | Launcher | 9.5:1 | 5.8:1 | 3.9:1 |
| Bright sky | Island menu | 8.2:1 | 5.0:1 | 3.4:1 |
| Current | Island menu | 10.4:1 | 6.4:1 | 4.3:1 |

With the compositor's real blur the chosen pair holds 4.5:1 on the worst wallpaper, and the old
secondary tone does not. This settles the real-stack half of §7.1 for the shell; the guard itself was
not run, because `tokens.toml` was not changed.

Not covered by this prototype: application windows, cards and the new controls, shadows, Geist, the
volume menu (it needs the audio duty), the window corner. §7.5, §7.6 and §7.8 stay open.

### Second pass: an application window

The same worktree then took the base into `tokens.toml` (window `#101115` at 0.86, card white at
6.7 %, hairlines, control and field fills, grey hover, faint merged into secondary, no grain),
regenerated the token files and built Cuprita. It ran in the nest beside the prototype shell, with
the blur rule the author's own niri configuration gives Celestina applications. Screenshots
`6-app.png` and `7-app-isla.png` under `niri/actual` and `niri/blanco`. Cuprita's controls are
today's (the switch, the segmented bar); only the material changed.

| Wallpaper | Where | Primary text | Secondary `#9ba3af` |
|---|---|---|---|
| Whitest | Window | 12.7:1 | 5.3:1 |
| Whitest | Card | 10.1:1 | **4.2:1** |
| Current | Window | 13.8:1 | 5.8:1 |
| Current | Card | 11.7:1 | 4.9:1 |

- **Secondary text inside a card falls to 4.2:1 over the whitest wallpaper.** The card's 6.7 % of white
  on top of the window is enough to lose the floor. Either the window gets denser (about 0.90), or
  the lighter secondary tone chosen for floating surfaces (`#bfc5ce`) becomes the only secondary tone.
  Not decided.
- The step from window to card measures 1.29:1 to 1.38:1, before counting the hairline.
- **The contrast guard assumes an opaque card.** Run on these tokens it reads the translucent card as
  white and fails almost every pair. Run with the card resolved to its opaque equivalent (`#1f2024`)
  it passes everything but one: the ghost hover on a card, 1.16:1 against a floor of 1.2:1. A white
  hover of 5 % is a hair too faint for the guard; about 6 % passes. The guard will need to composite
  translucent surfaces, or the card must stay an opaque token.

### Third pass: the window at 0.90

The author chose the denser window over a single lighter secondary tone. Rebuilt and rerun the same
way; the earlier captures are kept under `ventana-86/` (window at 0.86) beside the new ones.

| Wallpaper | Window | Secondary in the window | Secondary in a card |
|---|---|---|---|
| Whitest | 0.86 | 5.3:1 | 4.2:1 |
| Whitest | **0.90** | 6.0:1 | **4.9:1** |
| Current | 0.86 | 5.8:1 | 4.9:1 |
| Current | **0.90** | 6.3:1 | 5.4:1 |

§5.1 now says 0.90. Secondary text stays `#9ba3af` on windows and cards and `#bfc5ce` on floating
surfaces. One thing this does not fix: secondary text on a control's own fill (a placeholder in a
field, a label on a button) computes to about 3.1:1 to 3.5:1 over white. Text on a control should be
the primary tone, or the placeholder tone needs its own check.

### Blur: the mockups overstate it

The author noticed that the nested captures are more see-through and less blurred than the canvas.
They are. The canvas blurs with CSS at 30 to 40 px and raises saturation; the session's blur is niri's
soft profile (`passes 2`, `offset 2`, `saturation 0.9`), in the live configuration and in the nest
alike. The captures are the truth of today's compositor settings; the canvas is not.

A further pass raised the nest's blur to the strong profile the live configuration already defines for
dense glass (`passes 4`, `offset 6`). Captures in `previews/2026-11-26-suite-identity/niri-desenfoque-fuerte/` (strong blur).
It looks like the canvas: no wallpaper detail survives behind a surface. In the nest it was set
globally, because the stock niri on `PATH` refuses `passes` and `offset` inside a rule; the author's
patched niri accepts them per rule.

**Chosen by the author on 2026-11-26: the strong blur** (`passes 4`, `offset 6`) for Celestina's
surfaces. It is a change to his niri configuration, outside this repository, and costs more GPU per
frame behind every window and layer. It has not been applied to the live session. What it needs
there: the two values in the layer rule that matches `celestina-(panel|…|osd)` and in the window
rule that matches `org.celestina.*`, which only the patched niri accepts.

Contrast on the same captures, primary / secondary, the secondary being `#9ba3af` in windows and
cards and `#bfc5ce` on floating surfaces:

| Wallpaper | Blur | Window | Card | Island menu | Capsule |
|---|---|---|---|---|---|
| Whitest | soft | 14.4 / 6.0 | 11.7 / 4.9 | 8.2 / 5.0 | 8.2 / 5.0 |
| Whitest | strong | 14.5 / 6.0 | 11.9 / 4.9 | 9.9 / 6.1 | 9.5 / 5.8 |
| Current | soft | 15.2 / 6.3 | 12.9 / 5.4 | 10.4 / 6.4 | 12.5 / 7.7 |
| Current | strong | 16.7 / 7.0 | 13.2 / 5.5 | 13.1 / 8.0 | 13.1 / 8.0 |

The strong blur never lowers contrast and helps floating surfaces. Every pair holds 4.5:1 either way,
so the base does not depend on the blur for legibility.
