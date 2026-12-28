# Magnetita Android — design

- **Status:** accepted direction, 2026-09-09
- **Language:** MilaHub's pattern on the phone it was made for, in Samsung blue
- **Lineage:** the author's MilaHub application: its tokens, its screens and
  its glass, in Magnetita's blue (`AND-6-C`, approved 2026-12-28)

## Direction

Magnetita on the phone is a control surface you glance at: is the desktop
here, what does it want, one press to answer. It copies MilaHub's look, the
author's other app: a black canvas with one glow, a header that collapses, one
big hero card, item cards inside a card, grey pills, and frosted glass where
MilaHub has it (the tab bar, the notice, the page behind a sheet). The accent
is Magnetita's blue, not MilaHub's pink and mint.

Five rules, in the order they win:

1. **Black is the canvas.** Background is `#000000`; cards are near-black
   (`#07080A`, `#10141A`) at 60–80 % so the glow shows through. Depth comes
   from tint and blur. The app is dark only, whatever the system says.
2. **One accent, one semantic.** The accent is Samsung blue; it marks what
   is interactive and what is the desktop. The one semantic colour is a
   cool mint for *link alive*; red is reserved for a refusal.
3. **Type carries the hierarchy.** The header title is 32 sp; a section title
   is 32 sp bold; the hero figure is 36 sp ExtraBold with -1 sp tracking; a
   settings card title is 20 sp bold; body is 16/24.
4. **Shapes say what a thing is.** 28 dp for hero and settings cards, 20 dp for
   item cards, 32 dp for sheets, 26 dp for the list inside a sheet, pills for
   buttons and the tab bar.
5. **Motion is one clock per gesture.** A sheet rises once; the page and the
   tab bar shrink to 0.97 and the page blurs to 12 dp by how much of the sheet
   shows; a notice slides up in 400 ms; nothing bounces.

## Tokens

One theme, dark. There is no light theme.

| Token | Value | Role |
|---|---|---|
| `background` | `#000000` | the canvas |
| `surface` (`HeroDark`) | `#07080A` | hero and settings cards, at 80 % |
| `ItemDark` | `#10141A` | item cards, at 70 % |
| `surfaceVariant` (`PillDark`) | `#232323` | pills, round buttons, icon squares |
| `outlineVariant` (`HairlineDark`) | `#2C2C2C` | hairlines |
| `GlassTintDark` | `#1E1E1E` | the veil of the tab bar and the notice |
| `SheetListDark` | `#171717` | the list inside a sheet |
| `onSurface` | `#FFFFFF` | text |
| `onSurfaceVariant` | `#A9B4C4` | secondary text |
| `primary` | `#4D9FFF` | the accent, the desktop |
| `onPrimary` | `#001A3D` | text on the accent |
| `secondary` | `#9CC7FF` | quieter accent |
| `tertiary` | `#7CD9C0` | link alive |
| `error` | `#FF8A8A` | a refusal |

One glow lies behind the whole app (header, content and tab bar): `primary`
at 35 % alpha in a radial gradient from the centre of the page, 356 dp in
radius. No screen or header paints an opaque background over it.

Icons are `celestina-style/icons` (Lucide) as vector drawables, stroke 2.5,
tinted where used. There is no other icon library.

## Components

- **Header** — on the four tabs: `Magnetita` large and centred (32 sp) with an
  optional 36 dp action button under it (Ajustes: the technical data), 280 dp
  tall; it collapses to 110 dp with `Magnetita` and the tab's name in the
  accent, over a fade from black. Each tab collapses it from its own scroll,
  and a short page still scrolls enough to collapse it. Scan, pairing and the
  technical data keep a compact toolbar; so does Trackpad, whose pad needs the
  height.
- **Section title** — 32 sp bold, left, inside the content, with a grey 12 sp
  subtitle.
- **Hero card** — 28 dp, `#07080A` at 80 %, 24 dp inside: the PC's name, its
  state as a 36 sp figure (`Conectado`, `Buscando…`, `Conectando`, `Esperando`),
  the phone's battery and the shared files, and two pills.
- **Item card** — 20 dp, `#10141A` at 70 %, inside a 28 dp card (the player, a
  script).
- **Group** — a 28 dp card with an optional 20 sp bold title, rows of at least
  52 dp separated by `#2C2C2C` hairlines (Ajustes: Permisos, Opciones, PC).
- **Pill** — 52 dp, `#232323`, accent text and icon; it grows with the font. A
  round button is 36 dp visible and keeps a 48 dp touch target and a spoken
  name.
- **Tab bar** — glass: 38 dp side padding, 58 dp high, blur 30 dp, `#1E1E1E`
  veil at 55 %, noise 0.05, no border, shadow 16 dp; the selected tab is white
  on white 6 %, the others white at 50 %. Four destinations: Principal,
  Trackpad, Scripts, Ajustes. Hidden while unpaired, pairing, scanning and on
  the technical data. Before Android 12 the veil stays and nothing blurs.
- **Notice** — in-app, glass: 22 dp radius, 42 dp side padding, blur 20 dp,
  `#1E1E1E` veil at 40 %; a second one replaces the first. The share and
  clipboard activities and the service keep the system toast: they show over
  other apps.
- **Sheet** — 32 dp radius, black, 12 dp inset from the edges, no drag handle,
  a title and its content, lists in a 26 dp `#171717` card. The page behind
  blurs and shrinks; the pairing consent is drawn in the activity's own window,
  not in a dialog.

## Copy

Spanish, short, in the second person only when it asks the person to do
something (the pairing hint tells the person to scan the desktop's code).
States are nouns (connected, looking for the desktop). No exclamation marks.
