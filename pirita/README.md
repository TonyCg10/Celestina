# Pirita

Celestina's centre for Windows and Linux games and programs outside Steam: a library,
prefixes and runners, a console mode for the couch. It replaces Bottles,
ProtonPlus and a loose winetricks.

Written in Rust on the suite's toolkit. See the
[design](../docs/superpowers/specs/2026-12-20-pirita-design.md) and the
[plan](../docs/superpowers/plans/2026-12-20-pirita-plan.md).

## Architecture

| Area | Responsibility |
|---|---|
| `../celestina-rs/crates/pirita-core` | The pure domain; no window |
| `../celestina-rs/crates/pirita-io` | Host IO: children, copies, downloads, Wine, winetricks, the `bwrap` sandbox, the tray item |
| `console/` | Console mode: its navigation, views and words, used by the window and by the layer over a game |
| `run/` | The watcher of a running game and the pause strip |
| `src/` | The window, the layer over a game, IO and processes, on `celestina-app` |
| `../celestina-style` | Canonical visual tokens and assets, linked |
| `org.celestina.Pirita.desktop` | Desktop discovery and the «Modo consola» action |

## What it does

- **Library.** Bottles and loose programs, each with a Wine prefix, a runner
  and DXVK/VKD3D settings a program can inherit from its bottle or override.
  The first start offers to import Bottles' bottles. Pirita copies them, by
  reflink where the filesystem allows, and leaves Bottles' folder as it was.
- **Environments.** Create, rename, duplicate and delete them; every setting
  is on the bottle's page, with variables, DLL overrides and Wine's own tools.
  `"Traer de Bottles"` copies the newer saves of a Bottles bottle after
  backing up what was there.
- **Runners and components.** Pirita downloads GE-Proton, Proton-CachyOS,
  DXVK, VKD3D-Proton, dxvk-nvapi and LatencyFleX from their releases and
  checks the published checksums. You can add your own GitHub sources from
  the runners page; Pirita keeps them in `~/.config/pirita/catalogue.toml`.
  It runs Steam's own runners without writing to them, and installs
  dependencies with its own winetricks.
- **Play.** `pirita --run <program-id>` (started by the window) prepares the
  prefix as Bottles does, starts the program, follows it by a token in its
  environment, and records play time without the time it spent paused.
- **Isolation.** Every Wine process Pirita starts (the game and its
  launchers, installers, prefix creation, registry import, winetricks,
  `wineserver -k`) runs inside `bwrap`. A program sees the system read-only,
  its runner, its prefix, its executable's folder and the folders chosen in
  `"Carpetas que ve"`; the rest of the home is an empty folder. `"Red"` off
  removes the network; with gamemode on, only GameMode's D-Bus name is
  reachable, through `xdg-dbus-proxy`. A program that draws through X11 (the
  usual case, gamescope included) shares the session's IPC, which X needs:
  it can read and change the System V shared memory and the message queues of
  your other programs. A program in Wayland mode does not.
  `"Aislar el programa"` can be turned
  off for one program, which then runs as you. An isolated program never
  starts without `bwrap`. While Turmalina's Xbox mode is on, a sandbox does
  not get the DualSense's own nodes, so a game sees one pad; turn the mode on
  before starting the game, or let `"Mando"` do it. See the
  [isolation design](../docs/superpowers/specs/2026-12-24-pirita-isolation-design.md).
- **Linux programs.** A `.sh`, AppImage or ELF file is added as a loose
  program with a `Linux` badge. It has no prefix or runner, is not isolated
  unless `"Aislar el programa"` is turned on, and a file without execute
  permission gets it only from `"Dar permiso y jugar"`. See the
  [design](../docs/superpowers/specs/2026-12-28-pirita-native-design.md).
- **Controller.** `"Mando"` in `"Lanzamiento"` (a program's page or its
  environment's) takes `"Xbox"` or `"DualSense"` while that game runs, without
  touching Turmalina's own setting; `turmalinad` undoes it when the game ends
  or its watcher goes away. With two games, the newest wins; a game whose
  virtual pad a newer one removed may need a restart to see it again. Without
  isolation a game may still see both pads. Restarting `turmalinad` drops the
  leases of the games then open.
- **Scripts.** `"Antes de jugar"` and `"Al cerrar"` (a program's page or its
  environment's) run a file of the person's, outside the sandbox, with
  `PIRITA_PROGRAM` and `PIRITA_FOLDER` set; output is discarded. The game waits
  up to 60 s for the first and does not open if it fails;
  `"Jugar sin el script"` skips it once. A failure of the second only leaves a
  notice, and one still running after 60 s is left to finish. A new start
  waits for it. A script that an isolated game of the library could write, or
  ever could (every folder a sandbox bound writable is recorded in
  `~/.local/state/pirita/writable-folders`), is refused: move it out. That guard
  does not see a hard link to the script inside a game folder, an interpreter
  or a sourced file there, or a shared folder's submount reached by another
  path.
- **Pause.** Melibea suspends the focused game. With the gamepad's Guide (PS)
  button, console mode is drawn over the frozen game, on its output, with that
  game first marked `"En pausa"`; PS again, ○, or ✕ on it, resumes it. Another
  game can be started from there. The pad, the keyboard and the mouse all
  work there, and the hints follow the one used last. With no game live, PS on the focused window
  opens console mode. With `Mod+B` then `S`, the control centre
  appears over the game, on the game's output, with `"Seguir"`,
  `"Cerrar el juego"` and `"Ir a Pirita"`.
- **Opening.** From the press until the game has a window, its button and tile
  say `"Abriendo…"` and `"Cancelar"` closes it. A game with no window after a
  minute counts as running; one that ends first says why.
- **Tray.** The window hides once a game it sees start is running, and comes
  back when no game is running or paused. `"Ocultar en la barra"` in the title
  band hides it by hand. While a game is live or the window is hidden, an icon
  in the bar (a StatusNotifierItem) lists the games and offers
  `"Abrir Pirita"`, `"Ocultar ventana"`, `"Ocultar al abrir un juego"` (on by
  default, kept in `preferences.toml`) and `"Salir de Pirita"`, which leaves
  games running. A left click opens or hides the window, as opening Pirita
  again opens it. Without a tray the window never hides, and it shows itself
  if the tray goes.
- **Console mode.** `pirita --consola` shows a full-screen library for the
  gamepad. A second launch switches the open window to it. Its `"Opciones"`
  panel changes a program's environment, runner and cover without leaving it.

Pirita keeps its data under `~/.local/share/pirita/` and the play sessions in
`~/.local/state/pirita/sessions.tsv`.

You can bind console mode in your niri config, outside this repository:

```kdl
Mod+G { spawn "pirita" "--consola"; }
```

## Build and use

Pirita is one Rust package (its own workspace root and lockfile) built on the
shell's target:

```sh
scripts/build-production.sh
scripts/verify-production.sh
scripts/status-production.sh
scripts/complete-production.sh # canonical agent completion; updates ~/.local
```

## Project documents

- [Current status](STATUS.md)
- [Implementation roadmap](ROADMAP.md)
- [Author validation](VALIDATION.md)
- [Local agent delta](AGENTS.md)
