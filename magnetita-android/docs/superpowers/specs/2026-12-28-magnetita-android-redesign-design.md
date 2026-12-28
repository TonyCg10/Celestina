# Magnetita Android redesign — design

- **Date:** 2026-12-28
- **Unit:** `AND-6-B` (plan `magnetita-android/docs/plans/active/2026-09-13-app-design.md`)
- **Approved preview:** <https://claude.ai/artifact/63DtgWiMGSydNQEkw9oDPE>, approved by the author on
  2026-12-28 (home variant A, header "1, as today", no light mode)

## Intent

The app reads as a debug screen: permissions, identifiers and fingerprints on the home page. The
author opens it rarely. The home page must offer the few things worth opening it for; the rest moves
out of the way. The language stays One UI in Samsung blue, as `magnetita-android/DESIGN.md` has it.

Not goals: new link capabilities, changes to the Rust core or the wire, a light theme.

## Approaches

| Variant | Home | Outcome |
|---|---|---|
| A | PC card, send file, send clipboard, what plays | chosen |
| B | the desktop player full screen | rejected |
| C | PC state and two send buttons only | rejected |

## Screens

Four destinations in the floating pill, icon and label: `Principal`, `Trackpad`, `Scripts`,
`Ajustes`. The pill is hidden while unpaired, pairing and scanning.

- **Principal.** Collapsing header: `Celestina` large and centred; collapsed, at the toolbar start
  with the desktop's name in the accent. Then: PC card (name; state; phone battery when connected),
  ringing card while the desktop rings the phone, two tiles (`Enviar archivo`,
  `Enviar portapapeles`), compact player when the desktop has one, one card when a permission is
  missing (opens `Ajustes`).
- **Unpaired.** QR icon, `"Conecta tu PC"`, one button `"Escanear código"`.
- **Searching, connecting, waiting.** PC card says so; both tiles disabled; while searching, a hint
  card about the same network.
- **Trackpad.** Pad filling the page with left and right click buttons at its foot, text field pill,
  key row. Gestures and key codes unchanged.
- **Scripts.** One row per registered command with a run button and the same terminal icon; the
  result shows under the row that ran. Empty state.
- **Ajustes.** Groups `Permisos` (notifications; contacts, SMS and calls; screen control; files),
  `"Opciones"` (media notification switch), `PC` (the paired desktop and `"Datos técnicos"`).
- **`"Datos técnicos"`.** Address, desktop fingerprint, this phone's id and fingerprint,
  `Olvidar este PC`.
- **Pairing confirm and scan.** Same rules and copy as today; the confirm is a sheet.

The other tabs keep the left-aligned title of the preview; only `Principal` has the collapsing
header.

## Look

- Dark only, whatever the system says.
- Canvas `#000000` with one radial glow (accent at 25 %, from the top-left, fading to nothing)
  behind the whole app: header, content and pill. No screen or header paints an opaque background
  over it.
- Cards `#0F141C`, inner containers and hairlines `#1A2230`; accent `#4D9FFF`; link alive
  `#7CD9C0`; refusal `#FF8A8A`; secondary text `#A9B4C4`.
- Radii: cards 26 dp, sheets 32 dp, buttons 18 dp.
- System font (Samsung's on the S25 Ultra).
- Icons from `celestina-style/icons` (Lucide), as vector drawables; the Material icon library goes.
