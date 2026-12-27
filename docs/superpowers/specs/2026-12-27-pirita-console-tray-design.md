# Pirita: PS goes to your games, and Pirita waits in the bar

Unit `PIR-8`. One delivery, one landing, `maintenance`.

## Why

The author, playing on 2026-12-27: PS should freeze the game and show the other games, as a console
does; opening a game should tuck Pirita into an icon of the shell; the pause strip appeared on the
monitor with the cursor instead of the game's.

## Approaches, chosen by the author on 2026-12-27

Preview: `/home/toni/CODIGO/previews/2026-12-27-pirita-ps-bandeja/index.html`, variant A and icon
rule 1, both approved.

- **A (chosen):** PS freezes and opens console mode directly. B: the strip first, as today.
- **Icon 1 (chosen):** only while a game is live or the window is hidden. 2: whenever Pirita is open.
- Icon: a StatusNotifierItem with a dbusmenu. Celestina's tray already shows both; the shell does
  not change.

## Behaviour

1. **PS over a running Pirita game:** Melibea freezes it; console mode opens with that game first,
   focused and marked `"En pausa"`. The strip is not shown for this pause.
2. **PS over the console:** resumes the game paused last. So does ✕ (`"Ir al juego"`) on it. The
   console closes and the window hides again if it was hidden. Hint: `"Seguir <name>"`.
3. **PS over a second running game** pauses that one, never resumes the first. The watcher asks
   to suspend the focused window first and resumes only when Melibea answers that it is no game.
4. **✕ on another game** starts it; the first stays frozen.
5. **`Mod+B` `S`** keeps showing the strip. The strip appears on the output of the paused game's
   window, whatever has the focus; unknown window: the focused output.
6. **Opening a game** hides Pirita's window once the game has started. It returns when no game is
   live, by the icon, or by opening Pirita again. Never hidden when no tray host is registered.
7. **Window:** a title bar button `"Ocultar en la barra"`.
8. **Icon menu:** one disabled line per live game (`"<name> · jugando"` or `"· en pausa"`),
   `"Abrir Pirita"`, `"Ocultar ventana"`, a check `"Ocultar al abrir un juego"` (on by default,
   persisted), `"Salir de Pirita"`. A left click opens or hides the window. Quitting leaves games
   running.
9. **Turmalina's virtual pad** (`045e:028e` with `Turmalina` in its name) shows PlayStation glyphs.

## Not in scope

PS opening Pirita with no game live; shell changes; Melibea changes.

## Constraints

- The `pirita` crate is at 19,876 of 20,000 lines: make room first, new logic outside it.
- `TUR-3` is in progress and changes `pirita-io/src/sandbox/`: do not edit that folder; rebase
  onto it if it lands first.
- Copy only in `copy.rs` files. No blocking IO on the UI thread. Layout rules of `AGENTS.md`.
