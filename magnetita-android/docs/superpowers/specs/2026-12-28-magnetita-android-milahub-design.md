# Magnetita Android: MilaHub's visual pattern

- Approved by the author on 2026-12-28, blue accent, with frosted glass where MilaHub has it.
- Reference: `/home/toni/CODIGO/docs/planes/2026-12-28-magnetita-milahub-preview.html`.
- MilaHub source (read, do not edit): `/home/toni/.var/app/com.google.AndroidStudio/data/AndroidStudioProjects/MilaHub/app/src/main/java/com/example/milahub`.

## Why

AND-6-B (1.1.0) took MilaHub's token rules and components, not its screens. The author wants its look.

## Approaches

| | Trade-off | Picked |
|---|---|---|
| MilaHub's pattern with Magnetita's blue | same look, the app keeps its colour | yes |
| MilaHub's pattern with its pink and mint | closest copy, loses the suite colour | no |
| Keep AND-6-B's screens, restyle tokens only | cheap, does not look like MilaHub | no |

## Look

| Part | Value |
|---|---|
| Glow | accent 35 %, radial, centre of the page, radius 356 dp; replaces the top-left 25 % glow |
| Header | 280 → 110 dp, on the four tabs; title `Magnetita` 32 sp centred; collapsed: `Magnetita` + tab name in accent; 36 dp action button under the title (Ajustes: technical data) |
| Section title | 32 sp bold, left, inside the content, grey 12 sp subtitle |
| Hero card | radius 28 dp, `#07080A` at 80 %, padding 24 dp; figure 36 sp ExtraBold, -1 sp |
| Item card | radius 20 dp, `#10141A` at 60–80 %, inside a 28 dp card |
| Buttons | pill 52 dp `#232323`, accent text; round 36 dp |
| Settings cards | radius 28 dp, 20 sp bold title, rows of 52 dp with `#2C2C2C` hairlines |

## Glass

| Where | Value (MilaHub) |
|---|---|
| Tab bar | 38 dp side padding, 58 dp high, blur 30 dp, tint `#1E1E1E` 55 %, noise 0.05, no border, shadow 16 dp; selected: white 6 % and white ink; others white 50 % |
| Notice | in-app snackbar: radius 22 dp, 42 dp side padding, blur 20 dp, tint `#1E1E1E` 40 % |
| Behind a sheet | page blurred 12 dp and scaled to 0.97, the tab bar scales with it (`SheetBackdrop.kt`) |
| Sheet | radius 32 dp, black, 12 dp inset, list `#171717` radius 26 dp |

## Screens

- Principal: section `Tu PC` / `Emparejado`; hero with the PC name, the state as figure (`Conectado`, `Buscando…`, `Conectando`, `Esperando`), phone battery and shared files, the two send pills; player as item card. Ringing, network hint and missing permission stay as cards.
- Scripts: one 28 dp card of item cards.
- Ajustes: three titled cards (permissions, options, PC).
- Trackpad, scan, pairing, technical data: same layout, new tokens only.

## Non-goals

Light theme, new features, MilaHub's content, changes to the link or the service.
