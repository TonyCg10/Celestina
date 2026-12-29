# Pirita status

- **Updated:** 2026-12-28
- **Implementation:** `PIR-1` to `PIR-14`; see the ledger.
- **Author validation:** `VAL-PIR-1` to `VAL-PIR-58` in `VALIDATION.md`.
- **Known gaps:** no list view (1B); "Ir al juego" in console mode, for a
  running (not paused) game, only leaves console mode. Two programs of one bottle running at
  the same time sit in two PID namespaces around one `wineserver`
  (`VAL-PIR-15`). Hidden home folders (`~/.wine`, `~/.local/share/Steam`)
  and system folders cannot be shared, so a game installed there runs
  without its folder.

## Current checkout truth

- One Rust package `pirita` (`org.celestina.Pirita`, binary `pirita`) and the
  pure crate `pirita-core` (bottles, programs, inherited settings, Bottles
  import, launch plan, catalogue, the sandbox's folder rules and `bwrap`
  arguments), and `pirita-io` (the host IO and the sandbox runner).
- `PIR-8`: PS opens console mode over the paused game, the pause strip follows
  the game's output, and the window hides into a tray icon while games run
  (`pirita-io` `tray`, `preferences.toml`). Not seen on screen: no smoke ran.
- `PIR-10`: PS draws console mode over the frozen game on a layer of its own
  (`--sobre`), options live in a panel inside console mode, and a launch shows
  `"Abriendo…"` until the game has a window (`pirita/console`). Not seen on
  screen: no smoke ran.
- `PIR-12`: a program can be a native Linux file (`.sh`, AppImage, ELF), with no prefix
  or runner and isolation off by default. Not seen on screen: no smoke ran.
- `PIR-13`: `"Mando"` chooses Turmalina's Xbox mode per program or environment; the watcher
  leases it from `turmalinad` for as long as the game runs. Not seen on screen: no smoke ran.
- `PIR-14`: a script before playing and after closing, per program or environment, run outside
  the sandbox and refused when an isolated game could change it. Not seen on screen: no smoke ran.
- Command line: `--consola`, `--sobre PROGRAM-ID`, `--programa PROGRAM-ID`, `--run PROGRAM-ID`,
  `--exit-after`, `--metrics`.
