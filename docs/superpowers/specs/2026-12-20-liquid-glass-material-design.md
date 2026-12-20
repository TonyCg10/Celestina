# Liquid glass material: design

Date 2026-12-20. Author approved every point below (preview rounds 2026-12-18 to 2026-12-20).
Plan: `docs/superpowers/plans/2026-12-20-liquid-glass-material-plan.md`.

## Why

The suite's single tinted, blurred surface reads flat and muddy over the wallpaper. The author ran a
side trial of an Apple-like liquid glass and approved it for the suite: a clear liquid base with a lit,
refracting rim, and the content of a window on strong untinted frosted plates.

## References

- Approved HTML preview: `/home/toni/CODIGO/previews/2026-12-18-vidrio-liquido/index.html` (v27).
  Sections 0d (contrast), 0c (colours), 0r (radii), the B1 scenes. Earlier versions `index-vN.html`.
- Nested-compositor prototype, scope 2, all pieces passed (2026-12-20):
  `/home/toni/CODIGO/docs/planes/2026-12-18-vidrio-liquido-prototipo-niri.md` §9, patch
  `/home/toni/CODIGO/docs/parches-prototipos/niri-vidrio-liquido.patch` (applies on NIRI-MELIBEA
  `main` `c93d17b0`), screenshots `/home/toni/CODIGO/previews/2026-12-18-vidrio-liquido/nido/`,
  client `/home/toni/CODIGO/spikes/vidrio-liquido-cliente/`.

## Goals

- Every surface painted by the Rust stack (shell and the apps through `celestina-app`) uses the new
  material at once, from tokens and the toolkit, with no per-app work.
- Normal text keeps 4.5:1 on any wallpaper.

## Non-goals

- Symmetric layout and the icon pass (icons replacing action text, twelve animated glyphs): later,
  one app at a time, each with its own preview, using v27 as the guide.
- Lock screen and greeter: they do not use this material (own painters) and stay as they are.
- Light theme, adaptation of the liquid's tint to light wallpapers (rejected), progressive blur and
  thick lens (rejected).

## Anti-goals

- Any coloured tint on the liquid or the plates.
- Text below 4.5:1 on the liquid on some wallpaper.
- A blue fill on hover or press.

## Material (values)

| Piece | Value |
|---|---|
| Liquid base: windows, bar, island panel, OSD, menus, submenus, popups, notifications, launcher, modal | Compositor blur 2 px (floating surfaces: 2 px too), saturation 1.5, brightness 0.78, no tint. Edge refraction: band `min(30, 0.3 × shorter side)` px along the rounded outline, sampling up to 70 px inward (the preview's maximum, slider 140), quadratic fall-off, × 0.4 on surfaces under 60 px tall. Local knee on the result (below) |
| Local knee | Per pixel, after brightness: luma `l = 0.2126 r + 0.7152 g + 0.0722 b` on sRGB values; scale all three channels by `knee(l) / l`, `knee(x) = x` below 0.30, else `0.30 + 0.12 × (1 − e^(−(x − 0.30) / 0.12))` (ceiling 0.42). Keeps hue. Guarantees ≥ 4.5:1 for `#f7f8fc` |
| Rim | Painted by the app, antialiased: inset 1 px white 14 %, top-left 1.5 px white 42 %, bottom-right 1 px white 16 %, inner glow 20 px white 7 % (12 px on capsules). Shadow `0 18px 50px` black 35 % (capsules `0 10px 28px` 30 %) |
| Plates (every content panel that sits straight on a window's liquid: sidebar, cards, lists, drop zones; a box inside a plate keeps its own fill, plates never stack; the tray menu's card has no fill) | Compositor blur strong (prototype `plate-passes 4`, `plate-offset 3.5`, ≈ 44 px), saturation 1.35, brightness 0.56 over the base (0.44 effective), radius 20, hard edge white 13 %. No knee needed (4.7:1 on pure white) |
| Surfaces over a window (menu, submenu) | Only the liquid, no own fill. The modal: the app's own blur of the window under it, then the rim (Decisions) |
| Floating surfaces | One layer of liquid; rows and controls straight on it, no plate |
| Text | Opaque white `#f7f8fc` for every tone (primary, muted, faint); hierarchy by size only; weight 500 everywhere (titles too). Ink behind text and glyphs on the liquid only: `0 1px 1.5px` black 34 % plus `0 0 1px` black 28 % |
| Radii and spacing (option B) | Window 32, window inset and gap 12, plate and floating 20, plate and floating padding 8, row 12; spacing multiples of 4; heights 28 control / 36 floating row / 40 window row and field / 48 title band. Capsules half their height |
| Colours (option B) | Accent `#3e91ff` only on what is on (switch, check, slider fill) and focus ring `#6cabff`. Selected: white 10 % (`surfaceHover`). Hover: white (row `contentHover`, piece `surfaceHover`, control `controlHover`); no wallpaper tone. Danger: white text with a red (`#ff746d`) glyph in menus; filled red button in dialogs |

## Everything configurable in Cuprita (author, 2026-12-20)

No value of the material is a literal in code. The table above gives the **defaults**; each one is a
setting the person can change in Cuprita, applied live.

| Owner | Values | Where they live | How they apply |
|---|---|---|---|
| Compositor | Liquid blur, saturation, brightness; refraction band and reach, thin-surface factor; knee on/off, knee start and ceiling; plate blur (passes, offset), saturation, brightness, radius | `~/.config/niri/celestina-material.kdl`, written only by `celestina-settings` (Cuprita); `config.kdl` includes it once (`include "celestina-material.kdl"`, added by the author at the switch). Its `background-effect` window and layer rules match the suite's app-ids and layer namespaces | niri watches included files and reloads on change |
| App and shell | Rim (four alphas, widths, glow), ink (two shadows), text tones, weight, radii and spacing (window, inset, plate, floating, padding, row), control heights, colours (accent, focus, selected, hovers, danger and where it paints) | New `[material]` table in `~/.config/celestina/appearance.toml` (`celestina-settings`), defaults from `tokens.toml` | `look::follow_look` already delivers changes to every window; `Theme` is rebuilt from tokens + overrides, and layout reads radii and spacing from the theme, not from `radius::*` constants |

- **Shell liquid apart (LIQ-2):** the compositor's liquid values (blur passes and offset, saturation,
  brightness, refraction reach/band/thin, knee on/off/start/ceiling) exist twice: windows (`window-rule`)
  and shell (`layer-rule`, keys `shell_*`). Rim, ink, text, plates, shapes and colours stay common.
- **Guard rails:** Cuprita clamps every value to a range that keeps the rules: the knee ceiling at
  most 0.42 while text is `#f7f8fc` (4.5:1); plate brightness at most what keeps 4.5:1 on white;
  radii follow the concentric rule (inner = outer − gap) unless the person unlinks them. The contrast
  guard checks the defaults and the clamps.
- **Reset:** each group and the whole page reset to the token defaults.
- **Cuprita page (approved 2026-12-20, preview v28 §0e, option A):** a section of its own,
  `Material` (icon `layout-template`), after Apariencia in the sidebar. Eight cards: first `"LÍQUIDO"` (segmented `"Ventanas"` / `"Shell"`, page state, picks which liquid the `"VIDRIO"`, `"REFRACCIÓN"` and `"CONTRASTE"` cards edit), then `"VIDRIO"` (blur as eight steps `"1"`…`"7"`, `"Opaco"`,
  saturation, brightness), `"REFRACCIÓN"` (reach `"Cuánto desvía"`, band, thin-surface factor; `"VIDRIO"` also holds rim strength),
  `"CONTRASTE"` (local knee switch, start, ceiling ≤ 0.42 with its note), `"PLACAS"` (blur, saturation,
  brightness ≤ 0.58, radius), `"LETRA"` (weight 400/500/600, ink strength), `"FORMAS"` (window radius,
  inset, plate padding, row radius; a link button keeps them concentric), `"COLORES"` (six accent
  swatches `#3e91ff #8b7bff #2fbf8f #ff9f43 #ff6fae #f7f8fc`, selected and hover strength, danger
  red only on the glyph). Each card has a reset button (`rotate-ccw`, label `"Restablecer"`); a
  `"Restablecer todo"` button closes the page. Sliders are the suite's 28 px capsule. Every change
  applies live. Apariencia loses its `"Color del fondo en la interfaz"` row (no wallpaper tint any
  more) and `wallpaper_tint` is retired from `appearance.toml`.
- **Constants that remain:** only what is not look (protocol sizes, hit-test slop). Any `radius::*`,
  `spacing::*`, colour or alpha literal in a paint or layout path moves to the theme.

## Approaches considered

1. **Compositor does the optics, app does the rest (chosen).** Blur, brightness, refraction and the
   knee live in NIRI-MELIBEA's blend shader; plates are empty subsurfaces placed below the window,
   each with its own blur region, which the compositor blurs at the plate strength; the rim and the
   ink are painted by the app. Proven by the prototype (1.78 ms per frame vs 1.45 without effect, at
   1280×700).
2. App-side blur of its own content (`Painter::blurred`): cannot see the wallpaper; rejected.
3. Protocol extension carrying strength per region: more fork work and a private protocol; the
   subsurface stacking rule gives the same with the standard protocol. Rejected.

## Decisions

- **Strength by stacking:** a subsurface with a blur region placed **below** its parent gets the
  plate strength of the parent's rule; one placed **above** gets the liquid strength. Suite windows
  use only plates.
- **Modal and in-window notices (amended 2026-12-20, author chose A):** no subsurface. An empty
  child above the window would make the compositor blur the dialog's own text, which the app paints
  in the window. The app blurs its own content under the dialog (`Painter::blurred`, as before) and
  paints the card as liquid with its rim; the modal's edge has no refraction.
- **Contrast:** the knee replaces the tint as what keeps 4.5:1. `check-contrast-contract.py` checks
  text on the liquid against the knee ceiling (pure white backdrop → 0.42 → 4.5:1) and text on the
  plate against white × 0.56 × 0.78; the old tint checks go.
- **Rules that change in `DESIGN.md`:** §5.2 "no relief, no light" (the rim and the refraction are
  light); "blue means selected and nothing else" becomes "blue means on"; the wallpaper tint on
  hover is removed (the `[tint]` hover alphas and `Theme::tinted` callers); `textMuted`/`textFaint`
  become `#f7f8fc`; weight 500 becomes a token.
- **Without the effect** (`blur_available == false`): opaque `compositorGlassFallback` as today, no
  rim, no ink.
- **Two landings:** the compositor is another repository (NIRI-MELIBEA unit U12) and lands on its
  own `main`; Celestina lands once (LIQ-1). Installing the new niri binary and the `config.kdl`
  rules wait for the author's word (switch rule).
- **Sensitive paths:** the shell's polkit and keyring dialogs repaint with the material. LIQ-1 is
  therefore a security-path unit: up to 3 review rounds, and its landing runs the smoke's security
  phases.

## Left to the builder

- Option names in the compositor's `background-effect` rule (prototype used `plate-passes`,
  `plate-offset`, `plate-saturation`, `plate-brightness`, `plate-radius`, `brightness`,
  `refraction`); add `knee` (bool, default false so upstream configs are unchanged).
- How `celestina-wayland` hands an empty subsurface a buffer (a 1×1 transparent `wl_shm` buffer
  scaled with `wp_viewport`, or the EGL path), and how plate rectangles reach it from layout.
- Damage and animation details flagged open by the prototype: window resize and open animation,
  overview scale, nested subsurfaces, plates moving, the xray path.
