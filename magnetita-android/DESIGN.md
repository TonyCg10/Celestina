# Magnetita Android — design

- **Status:** accepted direction, 2026-09-09
- **Language:** Samsung One UI on the phone it was made for, in Samsung blue
- **Lineage:** the author's MilaHub application — its token philosophy and
  its One UI components, not its screens

## Direction

Magnetita on the phone is a control surface you glance at: is the desktop
here, what does it want, one press to answer. The language is One UI as
Samsung ships it, which is what the S25U's owner already has in hand:
pure black, one accent, big rounded groups, a large title that collapses
into a toolbar, floating pills for navigation, sheets that rise from the
bottom with generous radii and no handle. MilaHub proved that language in
pink and mint; Magnetita takes the same rules in blue.

Five rules, in the order they win:

1. **Black is the canvas.** Background is `#000000`; surfaces are
   near-black tinted toward the accent, never grey. Depth comes from tint
   and blur, not from shadows. The app is dark only, whatever the system
   says.
2. **One accent, one semantic.** The accent is Samsung blue; it marks what
   is interactive and what is the desktop. The one semantic colour is a
   cool mint for *link alive*; red is reserved for a refusal.
3. **Type carries the hierarchy.** A 32 sp medium title with tight tracking
   collapses to a 20 sp bold toolbar title; body is 16/24. No icon labels
   in caps.
4. **Shapes say what a thing is.** 26 dp for grouped cards and dialogs,
   32 dp for sheets, 18 dp for buttons, pills only for switches, chips and
   the floating navigation strip.
5. **Motion is one clock per gesture.** A sheet rises once; the navigation
   pill shrinks to 0.97 while a sheet is up; nothing bounces.

## Tokens

One theme, dark. There is no light theme.

| Token | Value | Role |
|---|---|---|
| `background` | `#000000` | the canvas |
| `surface` | `#0F141C` | cards, sheets, the navigation pill |
| `surfaceVariant`, `outlineVariant` | `#1A2230` | inner containers, hairlines |
| `onSurface` | `#FFFFFF` | text |
| `onSurfaceVariant` | `#A9B4C4` | secondary text |
| `primary` | `#4D9FFF` | the accent, the desktop |
| `onPrimary` | `#001A3D` | text on the accent |
| `secondary` | `#9CC7FF` | quieter accent |
| `tertiary` | `#7CD9C0` | link alive |
| `error` | `#FF8A8A` | a refusal |

One glow lies behind the whole app (header, content and pill): `primary` at
25 % alpha in a radial gradient from the top-left, 420 dp in radius. It is the
only decorative colour, and no screen or header paints an opaque background
over it. Frosted glass (`haze`) is reserved for the navigation pill.

Icons are `celestina-style/icons` (Lucide) as vector drawables, stroke 2.5,
tinted where used. There is no other icon library.

## Components

- **Header** — only on Principal: the title large and centred (32 sp),
  collapsing to 20 sp bold at the toolbar's start with the desktop's name in
  the accent; a fade from black only while collapsed. The other tabs carry a
  left-aligned 32 sp title; Trackpad, scan and the technical data a compact
  toolbar.
- **Group** — a 26 dp card in `surface` holding rows separated by hairlines.
- **Row** — icon in an inner square, title and detail, control at the right
  (chip, switch, chevron, run button). At least 58 dp.
- **Buttons** — 18 dp radius, at least 52 dp; round icon buttons and every
  other control keep a 48 dp touch target and a spoken name.
- **Pill navigation** — floating, blurred, four destinations with icon and
  label: Principal, Trackpad, Scripts, Ajustes. Hidden while unpaired,
  pairing, scanning and on the technical data.
- **Sheet** — 32 dp radius, `surface`, 12 dp inset from the edges, no drag
  handle, a title and its content. The pairing consent is drawn in the
  activity's own window, not in a dialog.
- **State** — the link's state is a line in the desktop's card, with a mint
  check when alive.

## Copy

Spanish, short, in the second person only when it asks the person to do
something (the pairing hint tells the person to scan the desktop's code).
States are nouns (connected, looking for the desktop). No exclamation marks.
