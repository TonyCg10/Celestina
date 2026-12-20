# Author validation — Pirita

This queue contains no implementation work and never blocks `ROADMAP.md`.
Every row needs the installed `pirita` (`complete-production.sh`), the real
session (niri, Melibea running) and the author's own games. Nobody but the
author runs Wine, a game or Pirita against the session.

## VAL-PIR-1 — Import the Bottles bottles and play

- **Status:** pending
- **Related implementation:** `PIR-1` (chunks 5, 8, 9, 12), plan
  `docs/superpowers/plans/2026-12-20-pirita-plan.md`
- **Requires:** Bottles' three bottles in place (Flatpak data folder)
- **Procedure:** start `pirita` for the first time; accept the import of the
  three bottles; play one game of each from `"Jugar"`; quit each game from
  inside it
- **Pass condition:** the import opens by itself; each bottle shows its
  programs and covers; launchers appear as secondary executables of their
  game; each game starts with the same runner, DXVK and VKD3D it had in
  Bottles; Bottles' folder is unchanged; play time appears after each game
- **Result:** not run by hand
- **Evidence:** the bottle, program and what differed from Bottles

## VAL-PIR-2 — A program with its own runner

- **Status:** pending
- **Related implementation:** `PIR-1` (chunks 4, 6, 11)
- **Requires:** `VAL-PIR-1`; two runners installed
- **Procedure:** in `Juegos`, give one program a runner other than the
  bottle's; pick an older Wine than the prefix last saw; then reset the row
  with `"Volver a como la botella"`
- **Pass condition:** the row shows `"Propio"`; the older Wine shows the
  warning plate before anything runs; `"Hacerlo suelto"` copies the prefix
  first and the bottle's prefix is untouched; the reset row shows `"Como la
  botella"`
- **Result:** not run by hand
- **Evidence:** the runners and the prefix sizes before and after

## VAL-PIR-3 — Pause, control centre and play time

- **Status:** pending
- **Related implementation:** `PIR-1` (chunks 2, 3, 9, 14)
- **Requires:** `VAL-PIR-1`; a gamepad with a Guide button
- **Procedure:** in a game, pause with `Mod+B` then `S`; resume from the
  control centre with `"Seguir"`; pause with Guide; resume with Guide; leave a
  game paused for ten minutes, then resume and quit
- **Pass condition:** the control centre appears over the frozen game within
  two seconds of each pause and leaves on resume; focus starts on `"Seguir"`;
  Esc and B resume; with two games running, Guide acts only on one; the play
  time recorded excludes the ten paused minutes
- **Result:** not run by hand
- **Evidence:** the times shown and the ledger line

## VAL-PIR-4 — Close a paused game

- **Status:** pending
- **Related implementation:** `PIR-1` (chunks 9, 14)
- **Requires:** `VAL-PIR-3`
- **Procedure:** pause a game; choose `"Cerrar el juego"`, then `"Cancelar"`;
  choose it again and confirm
- **Pass condition:** the first choice asks before closing; confirming ends
  the game within ten seconds; no Wine process of that prefix is left unless
  another program of the bottle is running
- **Result:** not run by hand
- **Evidence:** the processes left (`pgrep -a wine`) after the close

## VAL-PIR-5 — Download a runner and move programs to it

- **Status:** pending
- **Related implementation:** `PIR-1` (chunks 7, 8, 12)
- **Requires:** network
- **Procedure:** on `"Runners"`, download the newest GE-Proton and
  Proton-CachyOS; accept the update offer for the programs on the older one
  with `"Copiar prefijos y pasar"`; delete the old runner once nothing uses it
- **Pass condition:** the download shows progress and its checksum is
  checked; the affected prefixes are copied to `copias/` before the switch;
  the old runner can be deleted only when unused; Steam's runners are never
  offered for deletion
- **Result:** not run by hand
- **Evidence:** the versions, the copies made and their sizes

## VAL-PIR-6 — Install a dependency with winetricks

- **Status:** pending
- **Related implementation:** `PIR-1` (chunks 8, 11)
- **Requires:** network; a bottle that lacks `vcrun2022`
- **Procedure:** open the bottle's dependencies; install `"Visual C++
  2015–2022"`
- **Pass condition:** Pirita downloads its own winetricks once; the verb
  installs unattended; a name Bottles recorded shows `"Ya instalada"`
- **Result:** not run by hand
- **Evidence:** the verb, its duration and the winetricks version

## VAL-PIR-7 — Console mode with the gamepad

- **Status:** pending
- **Related implementation:** `PIR-1` (chunks 10, 13)
- **Requires:** `VAL-PIR-1`; a gamepad; the 4K output at scale 1.5
- **Procedure:** start `pirita --consola`; move through `"Juegos"`,
  `"Recientes"` and `"Botellas"` with the gamepad only; start a game; pause
  it with Guide and choose `"Ir a Pirita"`; resume it with `"Seguir"` from
  console mode; close another paused game with `"Cerrar el juego"`; go back
  with `"Gestionar"`
- **Pass condition:** console mode fills the output; the focused tile grows
  and the background follows it; the primary action matches the game's
  state; `"Seguir"` and `"Cerrar el juego"` reach the game within a second;
  a second `pirita --consola` raises the open one; with reduced motion
  on, tiles and background change without animation
- **Result:** not run by hand
- **Evidence:** what the gamepad could not reach

## VAL-PIR-8 — Without Bottles, ProtonPlus and winetricks

- **Status:** pending
- **Related implementation:** `PIR-1`
- **Requires:** `VAL-PIR-1` to `VAL-PIR-7` and `VAL-PIR-9` passed
- **Procedure:** uninstall Bottles, ProtonPlus and `~/.local/bin/winetricks`;
  run `VAL-PIR-1`'s games again
- **Pass condition:** every game still starts and records play time
- **Result:** not run by hand
- **Evidence:** anything that still reached for the removed programs

## VAL-PIR-9 — Covers, program settings, more actions and sources

- **Status:** pending
- **Related implementation:** `PIR-1` (completion of chunks 11–13)
- **Requires:** `VAL-PIR-1`
- **Procedure:** look at the library, a program page, a bottle page and
  console mode; on a program, edit its arguments, choose a DXVK and a VKD3D
  version, turn the virtual desktop on, then reset each row; open the
  more-actions menu on a program with a launcher and start the launcher;
  open the more-actions menu on a bottle; make the window narrower than
  720 px; on `"Runners"`, add a source from the sources plate; with Orca
  on, move through console mode
- **Pass condition:** imported covers show in the grid, the program header,
  the bottle list and console mode; a program without a cover shows its
  executable's icon; each edit shows `"Propio"` and the next launch uses it;
  the launcher starts without the game's arguments; the side list becomes
  an icon rail and every icon has its name; the new source appears in the
  sources plate and in `~/.config/pirita/catalogue.toml`, and its releases
  are listed; Orca reads the focused game and its place, as in "Victoria 3,
  2 de 12"
- **Result:** not run by hand
- **Evidence:** what drew a placeholder where a picture was expected, and
  any edit the launch ignored
