# Pirita: console mode over the frozen game, options inside it and "Abriendo…"

Unit `PIR-10`. One delivery, one landing, `maintenance`.

## Why

The author, after `PIR-8` (2026-12-27): PS takes them into Pirita instead of staying over the game;
the frozen last frame should be the background, as the pause strip had it; "Opciones" drops into
window mode; and nothing shows that a game is starting.

## Approaches, chosen by the author on 2026-12-27

Preview: `/home/toni/CODIGO/previews/2026-12-27-pirita-congelado/index.html`.

- Look: A, a bottom shelf with the game visible. **B (chosen):** the whole console over the darkened frame.
- Host (chosen by the planner): **a `pirita --sobre <id>` process** that runs the console app on
  `celestina-app-overlay`, the host the strip already uses (overlay layer, exclusive keyboard).
  Rejected: the watcher drawing it, which would copy the library and covers into `pirita/run`; an
  overlay layer inside the window process, which needs the shared app host to grow keyboard and level.

## Behaviour

1. **PS over a running Pirita game:** freeze, then console mode drawn over the game on its output:
   the frozen frame darkened, no blurred cover background. The Pirita window does not show or move.
2. **PS again, or ✕ on that game:** the layer goes and the game runs.
3. **✕ on another game:** it starts with "Abriendo…" in the layer; the layer goes when its window
   appears. The first stays frozen.
4. **Opciones:** a panel at the right inside console mode (window or layer): "Jugar"/"Seguir",
   "Cerrar el juego" (live only), "Entorno", "Runner", "Cambiar portada", 
   `"Más ajustes en la ventana"`. All by pad and keyboard; ○ goes back one level. Only the last one opens the window,
   on that program's page; over a game it leaves the game frozen and closes the layer.
5. **Abriendo…:** from the press until the game has a window: the button spins, the tile pulses, a
   bar runs, "Cancelar" closes it. In console mode and on the window's tile and button. Reduced
   motion: the text stays still.
6. **It does not open:** the button returns to `"Jugar"` and `"No se abrió: …"` says why.
7. With no game live, PS and `--consola` open the window's console mode, as today. `Mod+B` `S`
   still shows the strip.
8. **Keyboard and mouse** (added by the author on 2026-12-27): console mode, in the window and over
   the frozen game, panel and "Abriendo…" included, does every action by pad, keyboard and mouse.
   The hints follow whatever was used last, the pointer included, and are buttons themselves. The
   wheel moves the focus. The layer and the strip take the focus of the game's monitor, or niri
   gives them no keyboard.

## Constraints

- `pirita` is at 19,191 of 20,000 lines: move console mode to its own crate first.
- Copy only in `copy.rs` files. No blocking IO on the UI thread. Layout rules of `AGENTS.md`;
  every new screen and panel has a `check_fit` case.
- The layer must never outlive its use: a game that dies, a resume from anywhere or a crash of the
  watcher closes it, and Escape always does.
