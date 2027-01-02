# CelestinaStyle — design contract

- **Status:** accepted current visual contract
- **Language:** liquid glass for a pointer-driven Niri desktop: a clear liquid
  base with a lit, refracting rim, and the content of a window on strong
  untinted frosted plates; no grain
  ([ADR 0014](../docs/decisions/0014-suite-identity.md); material spec
  `docs/superpowers/specs/2026-12-20-liquid-glass-material-design.md`)
- **Scope:** the Qt/QML module was retired on 2026-12-20 (`QT-RETIRE-1`). The
  package is data that Rust reads: `tokens.toml`, `fonts/` and `icons/`. The
  Qt-era component and platform wording below (§3, §6, §8) is the visual
  reference the Rust controls follow, not a live module
- **History:** the S1-S6 migration, audits, measurements and dated evidence are
  preserved in the
  [roadmap archive](docs/history/roadmap-through-2026-08-03.md)

This document defines visual semantics and component behaviour. Current
implementation state belongs to [STATUS.md](STATUS.md), implementation work to
[ROADMAP.md](ROADMAP.md), and compositor/perceptual/assistive-technology checks
to [VALIDATION.md](VALIDATION.md).

Surface/foreground pairs use `<surface>Ink` (`accentInk` is the accepted
spelling of `onAccent`); the semantic pairing remains mandatory.

## 1. Direction

Celestina uses a clear liquid base, one restrained interactive accent that
means "on" or "selected", generously rounded plates and comfortable type under
large page headers. Surfaces are liquid, with plates for the content of a window (§5.2).
The rim and the refraction are light; the language has no grain and no colour
tint on the liquid or the plates.

The suite took this direction from One UI 8.5 and left it on 2026-12-06
([ADR 0014](../docs/decisions/0014-suite-identity.md)). The rules that carry
Samsung's desktop posture to a PC stay:

1. Reachability patterns do not transfer blindly. Dialogs are centred; bottom
   sheets, bottom search and floating back buttons are not desktop defaults.
   Floating pills, centred page titles and loose circular actions are not
   desktop defaults either; a window wears one fixed top bar.
2. Pointer interaction is first-class. Every interactive surface has a defined
   hover and pressed state.
3. Keyboard interaction is first-class. Focus visibility, order, containment
   and restoration are part of the component contract.
4. A 34→21 collapsing header is suitable only for a scrolling page with enough
   height; compact windows start collapsed.
5. Samsung dp values map 1:1 to logical px as a baseline. Responsive screen
   geometry remains local to each product.

## 2. Reference values

The shape values and the reference palette below come from Samsung's shipped
SESL/One UI support libraries and official design guidance. Celestina adapts
them through semantic tokens; an application never consumes this table as raw
literals. The shipped colours are the tokens of `tokens.toml` (§4, §5.2); where
this table and the tokens differ, the tokens rule.

### Shape and structure

- Master radius: 20 for dialogs, menus, sidebars and grouped list cards.
- Rows, tiles and content surfaces: 12; chips and thumbnails: 8; text buttons:
  10; search fields are pills; multi-line input areas take 12.
- Pills are reserved for switches, chips and floating tab/navigation strips.
- In-app corners are circular. Squircle/superellipse belongs only to app icons.
- Grouped rounded-card lists are the primary settings/list pattern. Hierarchy
  comes from grouping and whitespace, not a forest of separators.
- Side margins start at 24 logical px and adapt to the surface.

### Reference palette

| Role | Dark reference | Light reference |
|---|---|---|
| Window | `#010102` | `#f1f1f3` |
| Card/content | `#17171a` | `#fcfcff` |
| Elevated | `#2d2d30` | `#f6f6f8` |
| Primary text | `#fafaff` | `#010102` |
| Secondary text | `#99999e` | `#848487` |
| Divider | `#3a3a3d` | `#e4e4e7` |
| Accent | `#387aff` | `#387aff` |
| Danger/success/warning | `#fc6c65` / `#58db9c` / `#fc864c` | `#d93e36` / `#11a85f` / `#e65b17` |

Celestina ships one dark scheme with its own values, the graphite scheme of
§4 and §5.2. The Samsung columns are reference material only. The light column
does not claim that a light scheme is implemented.

### Typography, glass, depth and motion

- Reference type: variable grotesque, weight 500 everywhere (`weightBody`, `weightTitle`);
  expanded header 34→21, row title 17, secondary 13, dialog title 17, body 14,
  buttons 15 and toast 14.
- Glass: the liquid material of §5.2 and §5.3, values in `tokens.toml`
  `[material]`. No grain, no tint. One surface has a named exception (§5.3).
- Samsung's current visual-depth guidance treats blur and dim as restrained
  hierarchy tools rather than decoration to apply everywhere. Celestina keeps
  that boundary: blur belongs to the window and the floating level. See
  [Samsung visual depth](https://developer.samsung.com/one-ui/structure/visual-depth.html)
  and [Samsung basic layout](https://developer.samsung.com/one-ui/layout/basic.html).
- Depth uses blur paired with dim, dim alone or a soft low-opacity shadow.
  Never combine modal dim and a depth shadow on the same surface.
- Default motion curve: cubic-bezier `(0.22, 0.25, 0, 1)`; expressive variants
  use SineInOut80 `(0.33, 0, 0.2, 1)` or SineInOut90
  `(0.33, 0, 0.1, 1)`. Durations are steps of the ladder of §5.5.
- Press recoil is approximately 0.96 scale over the fast step with a release
  over the slow one.
- An input box, and anything drawn as one, is a place to type and not a
  button: it neither recoils nor changes on a press. Over the normal step a
  wash fades in under the pointer and an accent edge while it is typed in,
  danger while refused (`field_states`, `Plate::Field`).
  Linear timing is reserved for opacity-only changes.

## 3. Platform contract

Qt-era notes, kept as the reference for the Rust painter (the Qt floor no
longer applies).

- A layer-shell host may request real compositor glass through
  `ext-background-effect-v1` and render `GlassSurface.ExternalBackdrop` above
  that result. `GlassSurface` owns the shared tint, hairline and fallback; the
  host remains the sole owner of the compositor effect and its
  region.
- Application windows cannot sample other clients. They use bounded in-scene
  capture instead; an external-backdrop surface must never invent a
  `ShaderEffectSource` for another Wayland client.
- In-scene glass uses `ShaderEffectSource`/`MultiEffect` with a bounded
  `sourceRect`, downsampled pyramid blur and explicit update scheduling. Keep
  `blurMax` at or below 32 and use noise to dither banding.
- `liveCapture` is an explicit cost decision. The accepted default is
  event-driven recapture on show, move or resize; per-frame GUI-thread
  resampling is prohibited for an idle always-on surface.
- `RectangularShadow` is the Qt 6.9 floor for soft elevation. Shape paths and
  gradient strokes use GPU-backed `Shape` where available; CPU `Canvas` is not
  the shared silhouette implementation.
- Geist and `font.features` provide typography and tabular numerics.
  On Wayland, use Qt/curve text rendering where fractional scaling would make
  native hinting unstable.
- Animation performs no JavaScript work per frame. Always-on surfaces prefer
  render-thread animators; an interruptible spring needs a bounded integrator.
- An authored composite shader may replace multiple glass passes only when it
  preserves the same degradation and minimum-Qt contract.
- Offscreen QPA does not visually prove `ShaderEffectSource`, `MultiEffect` or
  compositor blur. Headless output may prove construction/layout only.

## 4. Token architecture and colour

`CelestinaTheme` is a typed singleton with three conceptual tiers:

- `ref.*`: primitive ramps and seeds, never consumed directly by applications.
- `sys.*`: semantic roles such as canvas, card, elevated, text, textMuted,
  accent, danger, divider, focusRing, scrim, glass, elevation and motion.
- `comp.*`: stable component anatomy such as button/field padding, switch,
  checkbox, slider and indicator metrics. Screen geometry is not a token.

Every semantic surface carries a matching ink role. Contrast is checked on the
actual painted pair rather than inferred from names.

The accepted dark mapping starts from the graphite `#101115` canvas, a grouped
card of white at 6.7 % over it (`card`), `#222831` elevated, `#f7f8fc` primary
text and one secondary tone, `#bfc5ce`. `textMuted`, `textFaint` and
`textMutedFloating` all carry that value: the author chose a single tone on
2026-12-06, on a board, after secondary text at `#9ba3af` measured under 4.5:1
on a hovered row and in a field. Primary text is unchanged. The sealed
interactive accent is `#3e91ff`, with dark `accentInk = #050608`.
`accentLift = #fcfcff` is derivation input and is never painted as body-size
ink on the bright accent.

Accent is the only interactive hue seed. Link, hover, pressed, focus and accent
washes derive inside `CelestinaTheme`, never in a consumer. `favorite` is the
one warm product exception. A closed semantic ink palette may distinguish
informational content glyphs, but it never colours surfaces, labels, thumbnails
or selection state. The same six glyph accents, in the order of
`usagePalette` (blue, violet, cyan, green, amber, coral), are the rank palette
for share visualizations: position i uses entry i mod 6. That is the one place
they fill an area: a treemap tile fills at `usageTileOpacity` (0.48, so the
light 11 px `text` caption keeps 4.5:1 on every hue), and a usage bar paints
its tone solid.

The palette is pastel (2026-10-08): the six hues are blue `#8bb8ff`, violet
`#c4b5fd`, cyan `#8dd8e3`, green `#9ee0b8`, amber `#f3cf8e` and coral
`#f5a8a0`; `glyphSymlink` and `glyphDevice` reuse the violet and the cyan, and
`glyphFile` `#b4c1d3` / `glyphNavigation` `#9fb3cc` stay neutral silver-blue.
Success, warning and favourite soften with them (`#8ee0b4`, `#f7b27f`,
`#f3cf8e`), and so do the code colours (string `#9ee0b8`, number `#f3cf8e`,
keyword `#c4b5fd`, comment `#95a3b3`). The sealed accent `#3e91ff` and danger
`#ff746d`, the cards, the canvas and the glass did not change on that date.

Wallpaper and artwork are hostile input, so the washes laid over them are
roles with a measured floor rather than a generic dim. `mediaScrim` keeps
media text readable over a cover. The general `scrim` stays lighter: it dims
a scene behind a modal card rather than carrying text.

Schemes are data, not comment-swapped blocks. Only the dark scheme currently
ships. A future light scheme requires a complete token set, consumer evidence
and its own accepted checkpoint.

## 5. Visual system

### 5.1 Shape, density and roundness

A person picks a density (`Compact`, `Normal`, `Roomy`) and a roundness
(`Straight`, `Soft`, `Current`). Every app, the shell and the lock read them;
`Normal` with `Current` is the default. A view takes these metrics from its
theme (`theme.spacing`, `theme.metrics`), never from the fixed constants.
Icons, fixed widths, hairlines and switches do not change with density, and
bar and island capsule geometry never changes (compositor struts). The
text scale (§5.4) is a separate setting. `scripts/check-style-literals.py`
refuses literal metrics and colours in the views of UI crates.

| Metric (logical px) | Compact | Normal | Roomy |
|---|---|---|---|
| spacing `xs sm md lg xl xxl xxxl` | 2 6 8 12 16 18 24 | 4 8 12 16 20 24 32 | 6 12 16 20 24 32 40 |
| Window row | 32 | 40 | 48 |
| Floating row | 30 | 36 | 44 |
| Large row | 44 | 52 | 60 |
| Compact control | 24 | 28 | 34 |
| Button | 30 | 36 | 42 |
| Field (shell, lock, greeter) | 30 | 34 | 40 |
| Field in an app window (`windowed()`) | 30 | 36 | 42 |
| Title band | 40 | 48 | 56 |
| Window margin | 8 | 12 | 16 |
| Plate padding | 6 | 8 | 10 |

Roundness multiplies the radii by `k` (0.3, 0.65, 1.0):

| Radius | Rule | `Straight` | `Soft` | `Current` |
|---|---|---|---|---|
| Window | 32k | 9.6 | 20.8 | 32 |
| Plate and floating surface | 20k | 6 | 13 | 20 |
| Row (at `Normal`) | the larger of 3 and plate minus plate padding | 3 | 5 | 12 |
| Field | 10k | 3 | 6.5 | 10 |
| Button | a capsule at `Current`, else 14k | 4.2 | 9.1 | capsule |
| `radiusLg`, `Md`, `Sm`, `Xs`, `Input` | 20, 12, 8, 3, 12 times k | | | as listed |

Switches and chips are capsules (`radiusPill`) at every step. `radiusInput` is
for multi-line input areas. Where a text button may not be a capsule it takes
`radiusButton` 10.

Radius scales down with element size. Nested corners are concentric: an outer
radius equals the inner radius plus the inset between them. Text or a glyph
that touches a corner sits at least `cornerInset(radius)` from it,
`ceil(0.3 × radius)`, or the arc clips it. Only a focus ring may enter that
inset, and nothing crosses the panel edge.

The compositor cuts the window corner: Cuprita writes the chosen window radius
into the niri configuration it owns, so windows and their contents agree.

### 5.2 Liquid, rim, refraction and plates

Every surface the Rust stack paints is the liquid base or a plate on it. The
numbers live in `tokens.toml` `[material]`; each is a default a person can
change in Cuprita.

- **Liquid** (windows, bar, island panel, OSD, menus, submenus, popups,
  notifications, launcher, modal): the compositor blurs the backdrop lightly
  (`material.liquid.passes` 1, `offset` 1.0, about 2 px), saturation 1.5,
  brightness 0.78, no tint. A menu or submenu over a window is only liquid,
  with no fill of its own. The shell's own menus and the open island are the
  exception: loose pieces of liquid with no window box (§5.2.1). The modal and
  an in-window notice sit on the app's own blur of the window under them, with
  the rim and no refraction.
- **Refraction:** along the rounded outline a band `min(30, 0.3 × shorter
  side)` px wide bends the backdrop, sampling up to 70 px inward with a
  quadratic fall-off, times 0.4 on surfaces under 60 px tall.
- **Knee:** per pixel, after brightness, luma above `material.knee.start`
  (0.30) is compressed towards `material.knee.ceiling` (0.42) with the hue
  kept. It guarantees 4.5:1 for text `#f7f8fc` on any wallpaper.
- **Rim**, painted by the app: an inset 1 px line white 14 %, a 1.5 px
  top-left edge white 42 %, a 1 px bottom-right edge white 16 %, an inner glow
  20 px deep (12 px on capsules) white 7 %, and a shadow `0 18px 50px` black
  35 % (capsules `0 10px 28px` 30 %).
- **Plates** (every content panel that sits straight on a window's liquid: sidebar, cards, lists, drop zones; a box inside a plate keeps its own fill): strong compositor blur
  (`material.plate.passes` 4, `offset` 3.5), saturation 1.35, brightness 0.56
  over the liquid, radius 20, a hard edge white 13 %. A floating surface has
  one liquid layer and its rows and controls sit straight on it, with no plate.
  The exception is a floating panel with pages of content (the vault menu): it
  puts that content on plates over its liquid. Menus of rows stay plain.
- **Ink:** text and glyphs on the liquid carry `0 1px 1.5px` black 34 % and
  `0 0 1px` black 28 %. Plates carry none.
- **Shape:** radii, insets and heights follow §5.1. A capsule is half its
  height.
- **Without the effect** (`blur_available == false`): opaque
  `compositorGlassFallback`, no rim, no ink.

Control states keep the neutral ladder on a plate or on the liquid:

| What | Fill |
|---|---|
| Control at rest | `controlFill` white 13 %; `inputFill` white 10 % for a field; `pillFill` white 13 % for a pill |
| Control under the pointer | `controlHover` white 19 %, hairline `hairlineControlHover` |
| Control pressed | `controlPressed` white 6 % |
| Row or cell under the pointer | `contentHover` white 6.7 % |
| Piece or ghost control under the pointer | `surfaceHover` white 10 % |
Hover is always white; no wallpaper tone enters it. The card level
(`card`, `hairlineCard`, `hairlineWindow`, `glassTint`, `hairlineFloating`)
remains in the tokens for in-scene glass and the opaque fallback.

The hairline is a plain 1 px stroke inside the shape, all the way round, in
white at the level's alpha. It has no gradient.

One level-2 hairline is stronger. `hairlineControlStrong` (white 32 %, and
`hairlineControlStrongHover`, white 44 %, under the pointer) draws the controls
whose edge is their only boundary: the check capsule when it is off, the
slider's channel and the field. Buttons keep `hairlineControl`: their label
identifies them. Nothing paints the strong hairline yet.

Open: what the strong hairline does on press. A press removes a control's
hairline (below), which would leave an unchecked capsule with no edge; kept
over `controlPressed` it measures 2.99:1 on the card over a white backdrop,
under the 3:1 floor. The unit that paints these controls settles it first.

Selection is the accent, not a level:

| What is selected | Treatment |
|---|---|
| Row, side-list item, current tab in a list, "active" indicator | `selectedWash` (accent 15 %) and a leading bar `selectedBar`, `selectionIndicatorWidth` (3) wide |
| Segment | the wash, no bar |
| Current choice in a menu | the leading bar, accent text and a check |
| Tile, key | the wash and a 1 px accent outline at half strength (`selectedOutline`) |
| Thumbnail | the wash and a 2 px accent outline |

Accent hover and press mix towards white or black, whichever moves away from
the ink, and hover stands at least 1.15:1 from rest. The focus ring and links
derive from the accent. A slider knob is dark on a light accent and light
otherwise, at least 3:1 against the fill; a muted slider fills white 30 % under
a light knob.

Three things sit on a level without being one. The sidebar and the top bar are
the window itself, with no fill and no hairline of their own. A row inside a
card has no hairline; its states are in §7. A selected row or place takes no
hairline.

State is a move between levels. The pointer raises a control one step, from
`controlFill` to `controlHover`, and the hairline strengthens with it. A press
drops the control below rest, to `controlPressed`, and the hairline goes.

A surface that lies over something that is not the window (a document's page,
a photograph) is opaque. `CelestinaSurface` with `overContent` paints the
canvas colour under its fill, the tone the same level shows on a window; a bare pill
over media takes `mediaScrim`, never `pillFill`.

The viewer's controls over a photograph or a film are the exception: the
side arrows, the top capsules, the filmstrip and the transport are liquid the
toolkit paints itself (`View::liquid`), as the compositor cannot see inside
the window. It blurs what lies under (2 px at one pass and offset 1.0) and
dims it with a per-pixel curve from the material's brightness (on dark) to its
knee ceiling (on white), all as set in Cuprita, then adds the capsule shadow, the rim and
the ink. It has no saturation and no refraction. Where the toolkit cannot
make the layer it keeps `mediaScrim`. The seek bar's time bubble stays
`mediaScrim`, and a switched on button and the seek and volume tracks keep a
`mediaScrim` plate under them, for their contrast.

`hairlineWindow` is defined and nothing paints it yet: the edge of a window is
the compositor's. How the card reads on the window, and the window's shadows,
are open and belong to the shell unit that paints levels.

`CelestinaSurface` owns the fill, ink, radius and hairline of levels 0 to 2.
Consumers choose a semantic role and own only layout, size and content. Raw
`Rectangle` remains valid for masks, thumbnails, progress and tiny indicators,
not as a parallel public styling API. The roles map onto the levels so:

| Role | Level | Fill | Hairline |
|---|---|---|---|
| `Canvas` | 0 | `canvas` | none |
| `Panel`, `Grouped`, `Content`, `Tonal` | 1 | `card` | `hairlineCard` |
| `Elevated` | 2 | `controlFill` | `hairlineControl` |
| `Selected` | accent wash, not a level | `selectedWash` | none |

`Elevated` keeps `elevatedInk`. `badgeFill` (white 5.5 %) is not mapped to a
role; it is a quieter plate than level 2 for small count badges and stays as it
was. `GlassSurface` and `GlassCard` are level 3. Their `StandardMaterial`
paints the hairline; the two opt-in roles of §5.3 do not.

Floating surfaces keep the shadow `GlassSurface` already draws when its
`elevation` is above zero (menu, pill and toast); a dialog takes a scrim and
no depth shadow. This unit changes neither. The identity direction's two
floating shadows are tokens, for painted surfaces:

| Tokens (`[shadow]`) | Surface | Offset, blur, colour |
|---|---|---|
| `capsuleOffsetY`, `capsuleBlur`, `capsule` | bar capsule | 10, 28, black 30 % |
| `floatingOffsetY`, `floatingBlur`, `floating` | menu, notification, launcher, indicator | 24, 60, black 45 % |

The window corner's shadow and the new controls are not built yet.

The scene below the liquid is hostile input, so the contrast guard checks
the material and not a tint: text `#f7f8fc` against a grey at the knee ceiling
(0.42, 5.01:1) and against white × plate brightness × liquid brightness
(0.56 × 0.78, 4.71:1), both held at 4.5:1. It also checks the Cuprita clamps
as the worst case (`material.clamp`: knee ceiling 0.42, plate brightness
0.57, which gives 4.57:1; 0.58 would give 4.44:1). The opaque fallback and the
in-scene glass are composited over black and white as before. Only a real
session proves that the blur is active.

Known inconsistency: `inputFillFocus` (`#b31a1e25`) did not change, so a
focused field is darker than a resting one, which is white 10 %.

#### 5.2.1 Menus without a box

The menus of the bar and the open island have no panel. Their pieces lie loose
over an oval halo of shadow and blur that fades out; the launcher keeps its
panel.

- **Pieces:** a tile where the words are needed, a round bubble where the icon
  says it alone, a standing level for volume. Each has its own liquid. A bubble
  shows its name to its left under the pointer and with keyboard focus.
- **Bare text:** a menu's subtitle and section labels lie on the background
  with no glass, in the ink, white or `material.bare.inkOnLight`, that contrasts
  more with what is behind, the halo's shadow counted. They are heavier: weight
  +`bare.weightStep` (200), icon stroke `bare.iconStroke` (3.2). Over a mid tone
  neither ink passes about 4.3:1.
- **Halo:** `material.halo` blur 10 px, shadow 10 %, reach 210 px. The oval
  passes outside the corners of the pieces' box at any setting, so no piece is
  ever out of it. The person sets the three in Cuprita.
- **Without the blur** each piece is filled with `compositorGlassFallback`.
- **Entrance:** the pieces are placed by the first one's progress and grow in
  turn. With reduced motion they only fade.
- **Scrolling:** a piece across the edge of a scrolled body is cut there, and
  dropped under 6 px. The compositor draws 32 shapes at most; the last ones past
  that lose their glass.
- **Focus:** the ring follows the piece. On bare text it takes the ink, and over
  a level's fill the colour of what reads there.

### 5.3 Glass

The compositor owns the liquid's blur, brightness, refraction and knee (§5.2);
the app paints the rim and the ink. For `InSceneCapture` (a surface the
compositor cannot back) the order is: bounded capture at full resolution, a
blur calibrated to a Gaussian of σ ≈ 12 px, the floating tint `glassTint` at
0.80, then a 1 px hairline in `hairlineFloating` over the tint.
`ExternalBackdrop` omits the capture and blur passes because the compositor
supplies them. There is no grain. There is one density: `Strong` is a
compatible name that paints the same material. Failure to capture or supply an
external backdrop degrades to the opaque canvas.

`StandardMaterial` is the full recipe above. Two opt-in roles remain in
`GlassSurface` for hosts that need them; no application or shell consumer uses
them today, and they belong to the removed Qt shell. `ContentSurface` paints
the canvas colour at `0.64` strength and pairs its neutral material polarity
with the host's foreground polarity. `ContextualVeil` paints `glassHighlight`
at `0.12` strength, about two percent of white. `glassHighlight` stays only as
this veil's tint; it is no longer a lit edge. Neither role paints the
hairline, and neither changes capture, compositor ownership or elevation. The
membrane geometry the Qt shell drew with them (the drop falling from the bar)
is no longer part of the contract. `silhouettePath` remains in the public API
as a vector fill for an edge-attached surface, with no stroke.

**The windows kept in the Island** are a menu of loose pieces like the
others, over the same halo, with one difference: a picture of a window is
opaque, so its piece shows no glass. The picture has the corner of a tile (12),
a hairline and a soft shadow; under it lie the application's icon (20) and the
title in the bare letter, in the ink the background asks for. Pictures of
different heights stand on their titles. A window with no picture yet is a tile
of glass with its icon. The pointer and the keyboard answer as on a tile. The
author approved it on 2027-01-01 (preview, option B); it replaces the exception
of 2026-12-27, a surface of its own with a darker blur.

The surface recaptures on its own size change. A movable host explicitly rearms
on show or position change. Wheel/pointer ownership and lifecycle remain the
host's responsibility unless a component below says otherwise.

### 5.4 Typography

Geist and Geist Mono (variable, OFL) ship in the module
([ADR 0014](../docs/decisions/0014-suite-identity.md)); no public component
depends on an accidental fontconfig choice. Geist is the interface face
(`CelestinaTheme.sansFamily`) and the only one the shell loads. Geist Mono is
the mono face (`CelestinaTheme.monoFamily`), for code only. Roles are:

`display 34` · `headerExpanded 30` · `headerCollapsed 20` · `title 17` ·
`rowTitle 15` · `body 13–14` · `rowSecondary 12–13` · `caption 11` ·
`mini 10`.

Body and titles use weight 500; hierarchy is by size only, and every text tone is `#f7f8fc`. Panel and bar numerics are set in Geist
with `tnum`, not in the mono face. A component reaches the mono face only
through `monoFamily`, which falls back to `monospace`.

Text is never cut by a letter count; the painter measures it. Paths and file
names are cut in the middle, other single lines at their end, and prose wraps.

The text scale is a host-controlled accessibility input like reduced motion:
`CelestinaTheme.textScale` (default `1.0`) comes from the suite's appearance
file, `~/.config/celestina/appearance.toml` (`text_scale = "compact" |
"normal" | "large" | "larger"`, factors 0.9, 1.0, 1.15 and 1.3, owned by
`celestina-settings`), and each application binds it once from its adapter
through `CelestinaAppearance`. Those values are the bases above: every `font*`
role is `Math.round(base * textScale)`. Only the nine type roles scale. Rows,
spacing and radii follow density and roundness (§5.1), not the text scale; a
row grows with it only where its height already follows its text's height.

### Two ladders

The roles above are the shell's ladder. It is the default `Theme`, and the
shell, the lock screen, the greeter, polkit and the keyring prompts keep it.
An application window uses a larger ladder, sized for desk distance. It lives
in `[type.window]`, and only `Theme::for_window` carries it:

| Role | Shell | Window |
|---|---|---|
| `mini` | 10 | 11 |
| `caption` | 11 | 12 |
| `rowSecondary` | 12–13 | 13 |
| `body` | 13–14 | 14 |
| `rowTitle` | 15 | 16 |
| `title` | 17 | 20 |
| `headerCollapsed` | 20 | 22 |
| `headerExpanded` | 30 | 30 |
| `display` | 34 | 34 |

The window also names its weights: body 500, title 600 and section label 650,
set with 0.05 em tracking. The text scale multiplies either ladder the same
way. The theme test `shell_theme_is_unchanged` pins the shell's values.

### 5.5 Motion

`easeOneUi` is the default curve. The duration ladder of `tokens.toml`
`[motion]` is `fast 70`, `normal 120`, `slow 220` and `exit 90`, with a hard
320 ms ceiling. No component writes a duration of its own: it takes a step of
the ladder, or a named token beside it (a control glyph's parts, a shell
menu's drop, a wheel notch). Debounces, waits, lingers, periods of spinners
and the life of a notice are not motion and stay with their owner. Recoil
applies only when it does not compromise pointer precision or content
stability.

**Content that replaces content** (a folder, a page, a selection mark) fades
in over `swapIn` (80 ms), starting at once, and out over `swapOut` (40 ms),
without blur. Menus, dialogs, notices and popups keep their blurred entrance
and exit on the ladder. A selection mark that moves between rows of one list
travels (one marker, `slides`); it does not fade row by row.

**The person's choices** live in `appearance.toml` and reach the shell and
every application live, through the theme (Cuprita, Apariencia):

| Key | Values | Default |
|---|---|---|
| `animation_speed` | `instant`, `fast`, `normal`, `slow`: the ladder and the named tokens at 0, 60, 100 and 160 % | `normal` |
| `content_change` | `fade`, `instant` | `fade` |
| `press_recoil` | `none`, `soft`, `normal`, `strong`: the press recoil of controls and rows at 0, 50, 100 and 200 % | `normal` |
| `bounce` | the same four, over the emphasized overshoot | `normal` |
| `scroll_edge` | `none`, `fade`, `shade`, `fade_blur` | `fade` |
| `scroll_edge_height` | 16 to 44 px in steps of 4 | 28 |
| `scroll_shade` | 20 to 95 % in steps of 5, for `shade` | 80 |

Reduced motion keeps its own route and works with every speed. The greeter
and the lock follow the ladder, not these choices.

**Scroll edge.** A scrolled body does not end in a hard cut: where more
content is hidden past its top or bottom, the content fades into the glass
over the edge's height (`fade`, alpha on the content, no colour laid over it),
darkens (`shade`), or fades with a blur of `scrollEdge.blur` (`fade_blur`).
The band grows with what is hidden, up to the height; with nothing hidden or
`none` nothing is drawn and nothing is paid. The scroll bar never fades. A
view marks the content of its scroll with `View::scroll_edges`; a body painted
by hand uses `Painter::soft_scroll`. Web pages keep their engine's edge.

Hosts inject `CelestinaTheme.reducedMotion` from
`CELESTINA_REDUCED_MOTION`. Spatial and scale motion becomes instant or is
disabled. An opacity fade may remain only when the component deliberately
specifies it. Every new or modified `Behavior`/`Transition` must expose this
route.

### 5.6 Iconography

UI glyphs use Lucide through semantic names that `celestina-paint` resolves from
`icons/`, in one flat stroke colour. A consumer resolves semantic names; it
does not address an asset path or draw a competing glyph.

Content icons are filled objects. Folder anatomy is owned in-tree; file-type
shapes derive from Phosphor's filled set, kept by hand in
`celestina/crates/celestina-app-kit/src/file_icon/shapes.rs`. Both
catalogues answer the same semantic names and fall back to the stroke glyph
rather than disappearing.

Content washes are derived in OKLCH and mapped into gamut by reducing chroma;
never lighten/darken in HSL or clip sRGB channels independently. Sheet, pocket
and emblem ink pair with the surface beneath them, and the guard enforces a 3:1
non-text floor against canvas/card/elevated. Never mask a gradient into a
stroked glyph: resampling makes the stroke fat and jagged.

## 6. Component contract

A public control is version 1.0 until an accepted compatibility policy
changes that contract.

### 6.1 Exported components

| Component | Contract |
|---|---|
| `CelestinaTheme` | Semantic colour, metric, type, motion and reduced-motion source of truth |
| `CelestinaAppearance` | Binds `CelestinaTheme.reducedMotion`, `textScale` and `wallpaperTone` once per window from three plain values the host's appearance adapter queues; takes no controller and draws nothing |
| `CelestinaIcons` | Stable semantic UI-icon lookup with a visible fallback |
| `CelestinaIconShapes` | Stable filled content-shape catalogue; consumers do not call its path data directly |
| `CelestinaSurface` | Level 0 to 2 semantic container; role owns fill/ink/radius/hairline (§5.2) |
| `CelestinaBackdrop` | Canonical quiet window background; no product state |
| `CelestinaButton` | Tonal, filled-accent, destructive, selected and ghost emphasis; compact/regular/prominent density; keyboard focus ring; press recoil on fill and content, never on the hit box; a checked `checkable` button paints as Selected; `helpText` is its accessible name and paints nothing |
| `CelestinaIconButton` | Icon-only action with the same emphasis, name and focus requirements as a button; its fill is always a circle, the one hover shape behind every glyph |
| `CelestinaCapsule` | Pill surface grouping a few Ghost icon actions into one control-shaped control; owns surface and spacing only |
| `CelestinaRowHighlight` | The one hover/press/selected/drag fill behind list rows, grid cells and column titles; the host reports states, it paints them and holds no pointer |
| `CelestinaIcon` | One name/fallback/tone API for Lucide-style UI glyphs |
| `CelestinaSectionLabel` | Semantic section heading with shared type/spacing, not product navigation state |
| `CelestinaTreemap` | A folder's children as rectangles laid out by the consumer (0..1 of the field); a `radiusMd` panel whose field is inset `spaceSm` (concentric with `radiusSm` tiles); outer tiles meet the field edges and neighbours stand `spaceSm` apart; a label, padded `spaceSm`, only on tiles wider than 4 and taller than 2 caption sizes; anatomy from `usageTileOpacity`, `selectedWash`, `contentHover` and `unavailableContentOpacity`; one Tab stop whose arrows walk tiles in reading order, Enter enters, Backspace asks to go up; Space and Delete stay unaccepted for the host; tone colours, current, marked and dimmed ids come from the consumer; no selection or action semantics of its own |
| `CelestinaUsageList` | A folder's children as rows with a share bar, size, percentage and optional detail; a `radiusMd` panel whose list is inset `spaceSm` (concentric with `radiusSm` rows); names elide right and the numbers column has one probed width ("8.888,8 GiB", tabular; the size never elides) so every name column matches; anatomy from `rowHeight`, `badgeFill`, `CelestinaRowHighlight` and the type tokens; one Tab stop whose Up/Down move, Enter enters, Backspace asks to go up; Space and Delete stay unaccepted for the host (the focused row is a plain slot, not the button, so no click steals Space); tone colours and marked ids come from the consumer; no selection or action semantics of its own |
| `CelestinaFocusRing` | Reusable 2 px exterior ring shown for `visualFocus`, never merely for pointer focus |
| `CelestinaTextField` | Radius-22 search/input anatomy, clear focus/error/disabled states and accessible naming |
| `CelestinaSlider` | Shared track/fill/thumb/focus/keyboard/wheel anatomy with hover and pressed states, plus a separate requested-but-unconfirmed mark |
| `CelestinaSwitch` | Desktop-tuned 44×26 pill, shared inset/thumb/track tokens, white thumb and accent track when on |
| `ListSection` | Grouped-card list anatomy; row data/actions remain with the host |
| `CelestinaTopBar` | The fixed application bar: `topBarHeight` canvas strip spanning sidebar and content; `leadingData` (navigation), left-aligned eliding `title`/`subtitle` at `fontTitle`/`fontRowSecondary`, `trailingData` of `CelestinaIconButton`s at `iconMd`; `ToolBar` role, no focus of its own; a `CelestinaButton` in `trailingData` fails the style guard |
| App bar title | In a Rust app window the bar is `topBarHeight` (48) high. The title sits on its left after the side list, or at `windowMargin` plus the brand inset when there is none, at window `title` in the title weight, never upper-cased. An optional `status_line` follows it. The brand name sits above the list at `body`. `topbar::title` builds the heading alone for bars that also carry tools. An app with a list titles the bar with the section's name; an app with documents, with the document's name, or with none when no document is open |
| `CelestinaSegmentedControl` | Peer destinations in one `radiusButton` plate on `card`, `compSegmentHeight` tall; the current segment wears `selectedWash`, with no bar, at `radiusButton − spaceXs`, concentric; icon plus label or `iconOnly`; one Tab stop, Left/Right/Home/End emit `activated(index)`, the host owns `currentIndex`; `PageTabList` of `PageTab`s with `selected` (and `checked`) state, named by their labels |
| `CelestinaInputShield` | Floating surface owns pointer hover/buttons/drag over its own box; wheel deliberately remains available to content unless the host overrides it; a hover-enabled host control opts out of the hover block or reads the shield's own `hovered`; a drag pressed on one of the surface's own text fields keeps the claim and carries that field's selection, a field of the covered content never selects through it |
| `CelestinaModalLayer` | Scrim, input shielding, focus containment/restoration and modal accessibility floor |
| `CelestinaFolderIcon` | Filled in-tree folder shape with semantic tone and contrast-safe internal ink |
| `CelestinaFileIcon` | Filled semantic file-type shape with stroke fallback |
| `GlassSurface` | The floating material (level 3) over bounded in-scene capture or an explicit compositor-supplied backdrop, with an opaque canvas fallback |
| `GlassCard` | Glass surface with shared card anatomy/elevation, no application state |
| `GlassContextMenu` | Floating menu container with focus/input ownership and event-driven recapture |
| `GlassMenuItem` | Keyboard/pointer-operable menu row with role/name/state and semantic ink; its colour swatch is `compMenuSwatchSize` with a `swatchOutline` ring, and an automatic swatch draws a `compMenuSwatchSlash` slash in `textMuted` |

One screen uses a coherent button emphasis hierarchy rather than several equal
primaries. `CelestinaSlider` owns the pending mark because media requests are
not confirmed positions; the consumer owns labels, units and playback wording.

### 6.2 Specified, not exported

These are accepted shapes, not an implementation backlog. Add one only with a
real consumer and update status and affected consumer evidence in the same
checkpoint.

| Component | Accepted specification |
|---|---|
| `CollapsingHeader` | Page-owned 34→21 hierarchy; compact windows start collapsed and scroll owns the transition |
| `CelestinaDialog` | Centred, `dialogWidth` (360) wide, plate radius, padding `lg` and gap `md`, modal scrim, contained/restored focus and explicit primary/cancel semantics. In the app base the window under it is blurred at `modalBlurSigma` (6) beneath the scrim |
| `Toast` | Brief non-modal status that stays `motion.noticeDuration` (4 s), readable without focus theft and announced when semantically important |
| Window capsule | In an app window a capsule button is the button height of §5.1 (36 at `Normal`) high with `windowButtonPaddingHorizontal` (18) of padding and its label at window `body`. The shell and every system prompt keep the 32 px capsule. States are the shell's: hover, pressed with recoil, disabled, and the filled main and destructive kinds |
| Section label | Window `mini` in the label weight and tracking, upper-cased, in the faintest ink. It starts `sectionLabelInset` (16) from the card edge and leaves `sectionLabelGapBelow` (8) under it. Sections are `sectionGap` (24) apart. `controls::section` pairs the label with its card |
| Navigation group label | The same style as the section label, for a group of side-list items. `navGroupLabelAbove` (16) above and `navGroupLabelBelow` (4) below, at the item icon's x; the rail hides it |
| `Label` | The name of an icon-only control, shown in a floating popup. Only a control that is just an icon has one. The name is an infinitive (`"Reiniciar"`); a power switch says what pressing it will do (`"Apagar Wi-Fi"`). The control's key and, while it is off, the reason follow after " · " in the muted floating text (`"Matar el proceso · elige uno en la lista"`). It shows after the pointer rests 500 ms on the control (`LABEL_DELAY`), at once if another label closed less than 300 ms ago (`LABEL_GRACE`), and at once when keyboard focus lands on the control. It goes at once, without motion, on pointer exit, a press, a key, a scroll, loss of window focus, or a menu or modal opening. One label per window, and it never takes the pointer. Glass level 3 as the menu, 26 high, padding 0 10, `radius.sm`; the name in `type.rowSecondary`, key and reason in `type.caption` muted. One line, at most 320 px (`LABEL_MAX_WIDTH`) with an end ellipsis. It sits 6 px below the control (`LABEL_GAP`), centred, flips above near the output edge and slides sideways to stay on it. It fades in over `motion.fast` with a 2 px settle; under reduced motion it appears whole. These named constants are token candidates. The shell draws no labels: its callers pass a name only as the accessible name |

The app base's controls take their anatomy from `[control]`.

| Piece | Keys | Size |
|---|---|---|
| Capsule button (shell) | `capsuleButtonHeight` | 32 high |
| Icon button | `iconButtonSize` | 32 across; in lists and the shell, no fill at rest |
| Tool button | `capsuleHeight` | 36 circle (`controls::tool_button`, `tool_switch`) for an icon-only control in an app bar or tool row. Filled with `controlFill` at rest when the same bar or row holds a text button, field, segmented control or select; else no fill. A list row's icon button stays 32 and plain; the game row's play button is a filled 36 |
| Icon toggle | `iconToggleSize` | 34 square |
| Check capsule | `checkCapsuleWidth`, `checkCapsuleHeight` | 44 × 28 |
| Panel tabs | `capsuleHeight` | `controls::segmented_tabs`: a segmented control on a plate, each segment an icon and its label, equal widths, the selected wash sliding |
| Search field | `fieldHeight` | `controls::icon_field`: the field with its glyph before the typed text |
| Capsule slider | `sliderHeight`, `sliderHeightHover`, `sliderFillMin` | 28 high, 34 under the pointer, fill never under 30 |
| Field | `fieldHeight`, `fieldRadius` | 34 high and radius 10 at `Normal` and `Current` (§5.1). In an app window the field, the segmented control and the select are `metrics.button` high (36), as every bar control |
| Menu row | §5.1 | floating row height and row radius: 36 and 12 at `Normal` and `Current` |
| Suite sidebar and column | `sidebarWidth`, `sidebarRailWidth`, `sidebarCollapseBelow`, `contentColumnMin`, `contentColumnGap` | 232, rail 56 in windows under 720, columns at least 480 wide, 24 apart |
| Two-line row | `twoLineRowPadding` | 6 above and below; the row is at least a large row high |

The side list is a plate at full window height for every app, 232 wide
(rail 56). It holds items, optional group labels, status rows and a footer
inside the card. An item is an icon, a title cut with an end ellipsis and an
optional badge; a status row adds short text at its end (warning ink when it
warns) and may be dimmed while staying selectable. The footer holds one
capsule button, which becomes its icon button on the rail. Ctrl+1 to Ctrl+9
and the keyboard order count items only. Items are a window row high (§5.1).

Siderita keeps its own list on the same metrics: width 232, the plate, the
group label of `nav::group_label`. Its rows are the compact control plus 6
(34 at `Normal`), not a window row, and it
keeps what the shared list does not do: renaming a row in place with F2,
wheel scroll that follows focus, several current rows at once, the phone's
status dot, the count of hidden devices, an icon tone per section, and the
file chooser, which uses the same panel without the rail.

### Page kinds

Content starts at the bar title's x: the window margin plus a plate's padding
from the side list's edge (20 at `Normal`), and ends at the window margin
(`page::content_width`).

- **Cards.** A page of sections is `page::cards`. With `c` cards and content
  width `w`, `n = min(c, floor((w + 24) / (480 + 24)))`, at least 1, and each
  column is `(w − 24(n − 1)) / n` wide. There is no maximum: a wide window gets
  more columns, a page with fewer cards than columns stretches them. Sections
  keep their order and are split into contiguous columns, the smallest tallest
  column by weight; a tie keeps more on the left; no column is empty. Cards,
  labelled or not, and columns are `sectionGap` (24) apart. Only cards go in
  `cards`; a bare button, note or status line goes above or below it at full
  width, else it takes a column alone. `page::stack` is one column with the same
  gap.
- **What fills.** Lists, grids, tables, documents and editors take the content
  width. A list a person acts on shows every entry and the page scrolls; it
  never ends in a count of hidden ones (`"y 1 más"`) that cannot be opened.
  Chat bubbles keep their own measure. Text drawn straight on the glass
  (an editor, a long list, a thread) sits on `controls::card`, so it has a
  plate under it; empty and error states have none.
- **Start screen.** A window with nothing open is `start` (`celestina-app`
  pieces): a state tile, the title, a lead, the actions in one row, an optional
  refusal and a recents card, centred in the window. The block is
  `welcomeWidth` (560) wide, `welcomeWidthWide` (640) from `welcomeWideFrom`
  (1600) of window width. The recents card shows eight rows, fewer in a low
  window; when not one row fits, the whole page scrolls.
- **Graph.** `page::graph_height`: `graphHeightRatio` (0.28) of its width, kept
  between `graphHeightMin` (200) and `graphHeightMax` (360).

**Guard.** `check_fit` fails a page that, from 1920 wide, stops short of the
right side without being centred, and a title band whose controls differ in
height or are closer than `spacing.sm`.

A section's action sits inside its card, at the end of its row, never on the
label line. What grows with the window is the cell, not the gap: a grid takes
as many columns as fit at its minimum cell and then stretches each cell to
fill the row, up to its maximum (`GridLayout`, the one owner of that
arithmetic).

| Grid | Min | Max | Gap | Aspect |
|---|---|---|---|---|
| Pirita library | 160 | 220 | 12 (rows 16) | cover 2:3, name below |
| Fluorita gallery | 170 | 240 | 8 | square |
| Siderita icons | 104 | 144 | 0 | 104:132, tile and glyph scale with the cell |
| Cuprita wallpapers | 176 | 260 | 8 | 16:9, full content width |

The end of a top bar keeps clear of the window's corner arc:
`corner_inset(radius) = max(16, round(radius × (1 − 1/√2) + 8))`,
16 at radius 0, 17 at 32, 20 at 40 and 22 at 48. The side list card stays at
the window margin; its own radius keeps it inside the arc. Between controls of
a bar or tool row the gap is `spacing.sm` (8); every control is
`metrics.button` high (30, 36, 42).

A segment's option is `segmentHeight` minus twice `spacing.xs`, 24; it has no
token of its own. In the app base a destructive button is filled with `danger`
and written in `dangerInk`, as the main button is filled with the accent; the
fill is `dangerHover` under the pointer and `dangerPressed` on press. With the
material's "red glyph only" option, a destructive menu item with a glyph keeps a
white label.

### 6.3 Shared pieces

Apps and the shell compose these from `celestina-app-pieces` instead of
drawing their own: the window frame (title band, side list, content and the
search field), the confirmation, unsaved and custom dialogs, the list row, the
empty, busy and error state, the banner, the chip, the hint and the selected
tile.

**Dialogs.** A confirmation puts its answers at the right: `"Cancelar"`, then
the action in danger with its verb. Focus starts on `"Cancelar"` and `Esc`
answers it. Deleting or forgetting something for good always asks. Unsaved
changes ask `"¿Guardar los cambios?"` and name the document: `"Descartar"` sits
alone at the left in danger, `"Cancelar"` and the main `"Guardar"` at the
right; focus starts on `"Guardar"` and `Esc` answers `"Cancelar"`.

**Verbs.** `"Borrar"` for the person's things, `"Olvidar"` for devices and
networks, `"Quitar"` for taking out of a list, `"Detener"` to stop (never
`"Parar"`), `"Actualizar"` for data, `"Comprobar"` for updates and
`"Recargar"` for web pages only.

**States.** An empty, busy or error state is a 56 px icon tile, a phrase, an
explanation and at most one action.

**Start screen.** `start` builds the empty window (§6.2 "Page kinds"). Its
recents rows come from `recent_row` (icon, name, folder in mono) or the app's own
rows at `window_row` height.

**Tall row.** A row with a second line (`tall_row`, `pieces::row` with a
detail) is at least a large row high with `twoLineRowPadding` (6) above and
below. A game row is 84 high: a 48×72 cover at the start, the name over its
detail, a filled play button. A cover without a picture draws its executable's
icon at 0.66 of the cover's short side, with no cap.

**Plate under text.** An editor, a long list and a thread sit on one
`controls::card` inside `window_margin` of the window edges; a banner or a find
card over an editor is `frosted` on top of it.

**Bar.** Title, trailing controls, search and its button are `spacing.sm` apart
and `metrics.button` high; the end keeps `corner_inset` from the edge. An
icon-only control is a `tool_button`.

**Search.** An app with search puts its field in the title band. When the band
is too narrow for it, a button takes its place. Ctrl+F opens and focuses it.

## 7. States and accessibility

Every interactive component defines `hover`, `pressed`, `selected`, `disabled`
and `focusVisible` when those states apply. A press is always seen as a sink —
the §2 recoil on buttons, `rowRecoilScale` on the plate behind a row or cell —
together with a change of fill; a control that only lights under the pointer
and never answers the press is a defect. Disabled uses a dedicated semantic
token, not arbitrary opacity. Selection uses the accent treatment of §5.2 and
keyboard focus uses the exterior focus ring.

State is a move between levels (§5.2). Interactive things fall in two
families, and `CelestinaRowHighlight` names them. **Controls** — buttons,
pills, sidebar rows, tabs, column titles — rest on the level-2 plate, rise one
step under the pointer and sink on press. A tonal button rests on `controlFill`
and rises to `controlHover`; pressed, it drops to `pressedWash` (white 10 %),
below its rest. Its hairlines are not painted yet (§5.2). A ghost control and
a sidebar row have no plate at rest and show `surfaceHover` (white 10 %) under
the pointer. A disabled slider or trim handle is `disabledShape`, the
secondary tone at the disabled opacity.
`pillFill` is a pill's plate. The contrast guard refuses a plate darker than
the card and a hover that does not rise above its rest. **Content** — the
files, cards and choices in the middle of a window — turns grey under the
pointer: its hover is white at `contentHover` (6.7 %), its press white at
`pressedWash` (10 %), and its selection is the accent treatment of §5.2. The
design asked for 5 % on hover; the guard's 1.2:1 floor for a ghost row,
measured on the composited stack, needs 6.7 %.

The accent means on (a switch, a check, a slider fill) or selected (§5.2), and
nothing else. A hover or a press never takes the accent, so a grey plate never
turns blue on the click.

Known inconsistency: in the controls family the hover fill and the press fill
are the same colour, white 10 % (`surfaceHover` and `pressedWash`), so a ghost
control or a sidebar row shows its press by the recoil alone.

Secondary text is one tone, `#bfc5ce` (`textMuted`; §4), on a hovered row, in
a field and on a floating surface alike.

Normal text meets at least 4.5:1 and large text 3:1 in every state. Meaningful
non-text shapes meet 3:1 against their actual surface. Static contrast checks
cover deterministic pairs on the composited stack, never on a translucent
fill read as opaque: the window over black and white, a card over the window,
a control over the card, a floating surface over the backdrop, and the washes
laid over hostile input (compositor glass and the media scrim) over black and
white extremes. Real wallpapers, artwork and assistive technology remain author
validation.

Two floors guard the app base's colours. `hairlineControlStrong`, composited
over a control plate and over `inputFill` on a card, holds 3:1 against that
card over black and over white. `dangerInk` holds 4.5:1 on `danger`,
`dangerHover` and `dangerPressed`.

Actions expose an accessible role, name, state and action. Lists, tabs,
selection, progress, errors, switches and sliders expose semantic state rather
than appearance alone. Modal components contain focus, disable the lower
surface and restore focus to the exact invoker.

## 8. Engineering and verification contract

- `scripts/gen-tokens.py --check` and the contrast checks, then the production
  build and affected consumers, form automated evidence according to
  [the verification standard](../docs/standards/verification.md).
- Colour derivation lives in `tokens.toml`: a derived role is written as its
  resolved colour and `test-gen-tokens.py` ties it to its recipe.
- The package is checked by `scripts/build-production.sh` and
  `scripts/verify-production.sh`. CelestinaStyle is not deployable;
  `scripts/status-production.sh` reports provenance.
- Appearance, compositor glass, motion perception, physical keyboard focus and
  AT-SPI are recorded separately in [VALIDATION.md](VALIDATION.md).
- Components never reach into `ref.*`. Until the compatibility checkpoint is
  closed, renaming a public semantic token or component is a breaking change
  requiring explicit author approval and all-consumer migration.

## 9. Sealed decisions

Sealed by the author on 2026-07-27; accent tuned on 2026-07-28:

1. **Accent:** One UI-adapted blue `#3e91ff`, interactive/active only, with
   `accentInk #050608`; `#fcfcff` is derivation input, not foreground ink.
2. **Typeface:** Geist for the interface and Geist Mono for code only (both
   OFL), shipped inside the module. Reopened on 2026-12-06 and sealed again by
   [ADR 0014](../docs/decisions/0014-suite-identity.md); it was Inter Variable.
3. **UI icon set:** Lucide (ISC), behind the semantic-name mapping.
4. **Schemes:** dark only for now. Light reference values remain documented,
   but a light implementation requires a future accepted checkpoint.

Changing a sealed decision requires an explicit new decision record; a local
component or app may not reinterpret it.

## 10. Sources

Samsung: One UI Design Guidelines and developer guide; SESL mirrors
`tribalfs/sesl-androidx`, `tribalfs/oneui-design` and
`OneUIProject/oneui-core`; Samsung Newsroom and contemporary One UI 8.5/DeX
coverage for the glass/floating-layer direction.

Wayland: the `ext-background-effect-v1` protocol; Niri 26.04 window-effects
documentation; KWindowSystem's compositor-effect client support.
