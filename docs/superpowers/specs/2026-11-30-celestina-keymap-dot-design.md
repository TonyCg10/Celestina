# Celestina keymap dot — design (CEL-D-033)

- **Date:** 2026-11-30
- **Unit:** CEL-D-033, standing plan CEL-TRACKS
- **Approved preview:** <https://claude.ai/artifact/F8kEAcronB8hrvcjfspK9M>,
  version 2, variant A, approved by the author on 2026-11-30. The preview is the
  reference for the implementation and the final review.

## Intent

The author asked on 2026-11-30: while a niri binding mode is active, replace the
light niri paints on both sides of the screens with a dot of the blue tint at
the bottom right, which becomes a menu of that mode's shortcuts, with a short
description of each, while the pointer is on it.

## What exists

- The side light is niri's `binding-mode-indicator` (the author's fork). `off`
  in that block disables it.
- The fork sends `{"BindingModeChanged":{"mode":"tools"}}` on its event stream,
  `null` for no mode, and replicates it on connect. `niri-ipc` 26.4.0 does not
  know the event. The fork has no IPC action that enters a mode.
- `celestina_shell::keybinds` already reads `binds` and `binding-mode` blocks
  from the niri configuration, in a probe child process.
- The overview's Shortcuts tab labels a bind with its
  `hotkey-overlay-title`, `"Abrir <program>"`, `"Ejecutar un comando"` or niri's
  raw action token.

## Goals

- A dot on every output while a mode is active; no dot, and no surface,
  otherwise.
- The pointer on the dot's corner grows it into the menu; leaving shrinks it.
- The rows come from the configuration niri reads. No list of shortcuts is
  kept in the shell.
- Every row says what the key does, in Spanish.

## Non-goals

- Clicking a row to run it, keyboard focus on the surface, a settings switch.
- A change to the compositor.
- Phrases for every niri action: only for the actions the author's
  configuration binds in its modes. Any other action keeps its raw token.

## Anti-goals

- A dot that stays after the mode ends, or that appears with no mode.
- A surface that takes the keyboard or blocks clicks away from the corner.

## Approaches

1. **A shell surface (chosen).** The shell already follows niri's stream,
   reads the binds and owns the glass menus. No compositor change.
2. **Drawn by niri.** Keeps an indicator without a shell, but needs text
   layout and pointer hover inside the compositor. Rejected: much larger.
3. **Reuse the OSD surface.** The OSD takes no pointer and lives per event;
   mixing both lifecycles was rejected.

For descriptions the author chose, on 2026-11-30, the mixed source: the shell
phrases niri's actions and application names; a `hotkey-overlay-title` in the
configuration always wins and covers script binds. The author also chose the dot
on all three outputs.

## Behaviour

- **Appear:** on entering any mode, a dot fades in and grows from 0.4 to 1 of
  its size in 200 ms.
- **Open:** the pointer entering the 48 by 48 px square at the output's bottom
  right corner morphs the dot into the card in 350 ms, curve
  `(0.22, 0.25, 0, 1)`. The accent fill gives way to the glass; the content
  fades in over 200 ms, starting 110 ms after the morph.
- **Close:** 150 ms after the pointer leaves both the corner square and the
  card, the content fades out in 100 ms and the card shrinks back in 350 ms. A
  return within the 150 ms cancels the close.
- **Leave:** when the mode ends, open or closed, the dot or card fades out in
  200 ms and the surface is destroyed. While it leaves it takes no pointer.
- **Mode change:** from one mode to another the surface stays; an open card
  stays open and shows the new mode, from the binds already read until the new
  read arrives. A mode change also makes again any output's missing surface.
- **Reduced motion:** movement and scale are one step; opacity fades stay.
- **Stream lost:** counts as no mode.
- **Layer:** Overlay, so a fullscreen window does not hide it. Unlike the
  niri light, it appears in screenshots and recordings.
- **Lock:** nothing special; the session lock covers every surface.

## Look (logical px)

- **Dot:** 14 px circle of `accent`, its centre 24 px from the right and bottom
  edges; a 5 px ring of accent at 22 % and a soft glow (16 px blur, 2 px
  spread, accent at 55 %).
- **Card:** 12 px from the right and bottom edges, Haze glass,
  `radius_lg` 20, a soft shadow (offset 10, blur 28, black 40 %), padding 8.
  Width follows its content, at least 280 and at most 480.
- **Header**, 40 high, padded 12: an 8 px accent dot, the map's name
  (`row_title` 15, semibold), and at the right, at least 24 px away, the chord
  that enters the map (`caption` 11, `text_lo`). A map entered from another map
  shows the chain, "Mod+H, Z".
- **Rows**, 32 high: a key column as wide as the widest row's keys, padded 12
  left and 6 right, then the description (`body` 13, `text_hi`), padded 12.
- **Key chip:** 22 high, at least 22 wide, padded 7, `control_fill`,
  `radius_sm`, 11 px semibold. The preview drew a 6 px radius, which is no
  token: `radius_sm` is the builder's call. Chips of one row stand 4 apart.
- **Footer:** a 1 px `divider` line (6 above and below, inset 12), then a 32
  high row: the chip "Esc" and `"Salir del mapa"` in `text_lo`. A map that binds
  Escape itself shows that bind as a row and no footer.
- **Too tall:** rows that do not fit the surface give way to a last line
  `"+N más"`.

## Content

- Rows follow the configuration's order. Binds whose description is the same
  share the first one's row, each with its chip. A bind hidden by
  `hotkey-overlay-title=null` is skipped.
- Map names: `tools` `"Herramientas"`, `apps` `"Aplicaciones"`, `bubbles` `"Minimizadas"`,
  `monitor` `"Monitores"`, `size` `"Tamaño"`, `window` `"Ventanas"`, `zoom` `"Lupa"`; any other
  mode shows its own name.
- Keys: `Left` ←, `Right` →, `Up` ↑, `Down` ↓, `Shift` `"Mayús"`, `Comma` `","`,
  `Period` `"."`, `Equal` `"="`, `Minus` `"-"`, `KP_Add` `"Num +"`, `KP_Subtract`
  `"Num −"`, `WheelScrollUp` `"Rueda ↑"`, `WheelScrollDown` `"Rueda ↓"`, `Return`
  `"Intro"`, `Space` `"Espacio"`, `Escape` `"Esc"`; anything else as written. A chord's
  parts are joined with a space: `"Mayús ←"`.
- Description, first that applies: the bind's title; the shell's phrase for the
  action; for `spawn`, `"Abrir <name>"` with the desktop entry's name, else with
  the program's basename; for `spawn-sh`, `"Ejecutar un comando"`; the raw token.
- A desktop entry answers a `spawn` when its id is `<program>.desktop`, or its
  `Exec` program's basename is the program; for `flatpak run <id>`, when its id
  is `<id>.desktop`.
- The overview's Shortcuts tab uses the same descriptions.
- Notes: an unreadable configuration shows the Shortcuts tab's own line; a mode
  with no binds shows `"Este mapa no define atajos"`. Until the first read of a
  mode run arrives, the card shows the header and the footer. Application names
  that arrive later replace the ones shown.

### Phrases

| Action | Description |
|---|---|
| `focus-monitor-left` / `-down` / `-up` / `-right` | `"Ir al monitor izquierdo"` / `"de abajo"` / `"de arriba"` / `"derecho"` |
| `move-column-to-monitor-left` / `-down` / `-up` / `-right` | `"Llevar la columna a la izquierda"` / `"abajo"` / `"arriba"` / `"a la derecha"` |
| `switch-preset-column-width` | `"Cambiar ancho prefijado"` |
| `switch-preset-window-height` | `"Cambiar alto prefijado"` |
| `reset-window-height` | `"Restablecer el alto"` |
| `set-column-width "±N%"` | `"Ancho +N %"` / `"Ancho −N %"` |
| `set-window-height "±N%"` | `"Alto +N %"` / `"Alto −N %"` |
| `maximize-column` | `"Maximizar la columna"` |
| `expand-column-to-available-width` | `"Ocupar el ancho libre"` |
| `center-column` | `"Centrar la columna"` |
| `center-visible-columns` | `"Centrar las columnas visibles"` |
| `consume-or-expel-window-left` / `-right` | `"Meter o sacar por la izquierda"` / `"derecha"` |
| `consume-window-into-column` | `"Meter ventana en la columna"` |
| `expel-window-from-column` | `"Sacar ventana de la columna"` |
| `toggle-window-floating` | `"Alternar flotante"` |
| `switch-focus-between-floating-and-tiling` | `"Foco entre flotante y mosaico"` |
| `toggle-column-tabbed-display` | `"Columna en pestañas"` |
| `magnify-in` / `-out` / `-reset` | `"Ampliar"` / `"Reducir"` / `"Tamaño normal"` |
| `minimize-window` | `"Minimizar la ventana"` |
| `enter-binding-mode "<mode>"` | `"Pasar al mapa <name>"` |

A `set-column-width` or `set-window-height` whose argument is not a signed
percentage reads `"Cambiar el ancho"` / `"Cambiar el alto"`.

## Surfaces

One layer surface per output while a mode is active or leaving: namespace
`celestina-keymap`, Overlay, anchored bottom right, 504 wide and the output's
height less 48, at most 720, exclusive zone -1, no keyboard. The blur region is
the card's shape while its opacity is 0.35 or more, because the compositor's
blur cannot fade; the dot asks for no blur. The input region is
the corner square, plus the card's shape while it is open.

## The author's configuration

Not part of the repository; changed at landing, with the author's permission:

- `off` in `binding-mode-indicator`;
- `celestina-keymap` in the two glass layer rules of the shell;
- a `hotkey-overlay-title` on `tools` C, O, S, W, G, R, V, M, on `bubbles` M,
  K, S, and on `apps` W (its program, `zen-browser`, matches no desktop entry).

With `off` set and the shell not running, nothing shows that a mode is active.

## Checks

- Unit tests of the parser, the event, the descriptions, the card's rows, the
  dot's state and the regions.
- A smoke phase `keymap` in a nest whose profile enters a mode from a pointer
  bind.
- In a nest: the dot and the card over the bar's menus, the shelf and an OSD
  placed bottom right; captures under `docs/evidence/`.
- The author's check in the real session: `VAL-CEL-D-033`.
