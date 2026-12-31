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
  programs and covers; each launcher appears as a program of its
  own; each game starts with the same runner, DXVK and VKD3D it had in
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
- **Result:** not run. Seen apart from this row, 2026-12-26: the author reported
  that an isolated game that used to close now opens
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
- **Requires:** `VAL-PIR-1` to `VAL-PIR-7`, `VAL-PIR-9` and `VAL-PIR-10` to
  `VAL-PIR-16` passed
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
  version, turn the virtual desktop on, then reset each row; open the more-actions menu on a bottle; make the window narrower than
  720 px; on `"Runners"`, add a source from the sources plate; with Orca
  on, move through console mode
- **Pass condition:** imported covers show in the grid, the program header,
  the bottle list and console mode; a program without a cover shows its
  executable's icon; each edit shows `"Propio"` and the next launch uses it;
  the side list becomes
  an icon rail and every icon has its name; the new source appears in the
  sources plate and in `~/.config/pirita/catalogue.toml`, and its releases
  are listed; Orca reads the focused game and its place, as in "Victoria 3,
  2 de 12"
- **Result:** not run by hand
- **Evidence:** what drew a placeholder where a picture was expected, and
  any edit the launch ignored

## VAL-PIR-10 — Every bottle plays isolated

- **Status:** pending
- **Related implementation:** `PIR-2` (chunks 2, 3, 4), plan
  `docs/superpowers/plans/2026-12-24-pirita-isolation-plan.md`
- **Requires:** `VAL-PIR-1`; a gamepad; sound on
- **Procedure:** open each bottle's page and check the «AISLAMIENTO» block
  (the folders came from Bottles' permissions); play one game of each bottle
  with sound and the gamepad
- **Pass condition:** each game starts, draws, plays sound and reads the
  gamepad; `pgrep -a bwrap` shows one sandbox per game; the folders sub-line
  says they came from Bottles' permissions
- **Result:** not run by hand
- **Evidence:** the game of each bottle and anything that failed only isolated

## VAL-PIR-11 — The home is not visible

- **Status:** pending
- **Related implementation:** `PIR-2` (chunks 1, 2)
- **Requires:** `VAL-PIR-10`
- **Procedure:** from inside a game or its launcher, open a file dialog and
  browse `Z:\home\toni`, then `Z:\home\toni\.ssh`
- **Pass condition:** the home shows only the folders Pirita binds (its data
  path down to the prefix and runner); `.ssh`, the documents and the
  keyrings are not there
- **Result:** not run by hand
- **Evidence:** what the dialog listed

## VAL-PIR-12 — «Red» off

- **Status:** pending
- **Related implementation:** `PIR-2` (chunks 2, 5)
- **Requires:** `VAL-PIR-10`; a launcher that goes online
- **Procedure:** turn `"Red"` off for that program; start it; turn it on again
- **Pass condition:** off, the launcher reports no connection; on, it connects
- **Result:** not run by hand
- **Evidence:** the launcher and its messages

## VAL-PIR-13 — Pause, Guide and close while isolated

- **Status:** pending
- **Related implementation:** `PIR-2` (chunk 3)
- **Requires:** `VAL-PIR-10`, `VAL-PIR-3`, `VAL-PIR-4`
- **Procedure:** run `VAL-PIR-3` and `VAL-PIR-4` with an isolated game; with
  gamemode on, check `gamemoded -s` while the game runs
- **Pass condition:** as `VAL-PIR-3` and `VAL-PIR-4`; gamemode reports the
  game as active; no `wineserver` or `xdg-dbus-proxy` is left after the close
- **Result:** not run by hand
- **Evidence:** `pgrep -a 'wine|bwrap|xdg-dbus-proxy'` after the close

## VAL-PIR-14 — A dependency installs isolated

- **Status:** pending
- **Related implementation:** `PIR-2` (chunk 3)
- **Requires:** `VAL-PIR-6`
- **Procedure:** run `VAL-PIR-6` again with another verb
- **Pass condition:** the verb installs; its download lands in
  `~/.local/share/pirita/cache/winetricks`, not in `~/.cache/winetricks`
- **Result:** not run by hand
- **Evidence:** the verb and the cache folder's contents

## VAL-PIR-15 — Two programs of one bottle at once

- **Status:** pending
- **Related implementation:** `PIR-2` (chunk 3)
- **Requires:** `VAL-PIR-10`
- **Procedure:** start a game; while it runs, start another program of the
  same bottle; play both a minute; close the second, then the first
- **Pass condition:** both run, `pgrep -c wineserver` shows one server for the
  prefix, and neither freezes. Each sandbox has its own PID namespace around
  the one shared `wineserver`, so a hang here means Wine needs both sandboxes
  in one namespace: record it as a new corrective unit
- **Result:** not run by hand
- **Evidence:** the two programs, the server count and any hang

## VAL-PIR-16 — A sandbox that cannot start says so

- **Status:** pending
- **Related implementation:** `PIR-2` (the failure plate, approved preview
  `/home/toni/CODIGO/previews/2026-12-24-pirita-fallo-aislamiento/index.html`,
  section 11, 2026-12-24)
- **Requires:** `VAL-PIR-10`
- **Procedure:** with a `PATH` that hides `bwrap` (for example a copy of
  Pirita's desktop entry with `env PATH=/usr/local/bin:/opt/none`), start an
  isolated game from the window, then from its launcher entry
  (`pirita --run`); restore the `PATH` and press the plate's retry button
- **Pass condition:** nothing starts unisolated; the program's page shows the
  amber plate with the reason and its retry button, and its tile shows the
  failure badge (`copy::NOT_STARTED`); after the retry the game starts and
  both go away
- **Result:** not run by hand
- **Evidence:** the plate, the tile and the retried start

## VAL-PIR-17 — Every page shows its content

- **Status:** pending
- **Related implementation:** `PIR-3`
- **Requires:** none
- **Procedure:** open Pirita; press `"Importar de Bottles"`; then open
  `"Runners"`, `"Componentes"`, a bottle and a program; with programs in the
  library, open `"Biblioteca"`
- **Pass condition:** each page shows its rows, buttons and tiles across the
  pane's width; none is blank under its title
- **Result:** not run by hand
- **Evidence:** a page that stays blank, with the window size

## VAL-PIR-FIT-1 — Pirita fits the new window sizes

- **Status:** pending
- **Related implementation:** `FIT-1`
- **Requires:** none
- **Procedure:** open Pirita; the Library, an environment, the import page, a program with the sandbox off and on, with and without tools
- **Pass condition:** no visible text says the word for a Bottles prefix; the copy says environment; a cover without art shows only the glyph and the name below is cut with an ellipsis; the shared-folders row is at full ink and its change button acts; the install button ends the dependency row and, when off, the row says why; the side list has the groups the environments group and the tools group and the footer the add-program button; the bar title sits where other apps' titles do; type follows the window ladder (body 14, title 20) and nothing is cut at text scale larger
- **Result:** not run by hand
- **Evidence:** a screenshot of anything that looks cramped, cut or off, with the window size

## VAL-PIR-FIT-2 — Pirita pages start at the title line and the library fills the row

- **Status:** pending
- **Related implementation:** `FIT-2`
- **Requires:** none
- **Procedure:** open Pirita at two window sizes; visit the Library, Runners, Components and a program; set the window radius to 48 in Cuprita and look at the settings icon in the top bar
- **Pass condition:** Runners, Components and the program page start at the bar title's line and are not centred; the add-origin button is the end of the last row of its card; no page is wider than the window; the library covers grow with the window to fill each row; at radius 48 the settings icon is inside the corner arc
- **Result:** not run by hand
- **Evidence:** a screenshot of what is off, with the window size

## VAL-PIR-18 — Console mode fits any window

- **Status:** pending
- **Related implementation:** `PIR-4`
- **Requires:** none
- **Procedure:** Open console mode (`pirita --consola`) maximized, at half the screen width and at 1280×800.
- **Pass condition:** at every size no piece overlaps another; the cards drop at the small sizes and the played time joins the environment line; the focused art shows only when it fits; text stays readable (title and hints not below their floors); `"Gestionar"` shows its icon.
- **Result:** not run by hand
- **Evidence:** what looked wrong, with the window size

## VAL-PIR-19 — DualSense glyphs

- **Status:** pending
- **Related implementation:** `PIR-4`
- **Requires:** none
- **Procedure:** With the author's DualSense connected, open console mode and the control centre over a paused game.
- **Pass condition:** the hint bar shows PlayStation glyphs (✕ to play, Options, ○ to leave); with a generic pad, if there is one, it shows by-position glyphs (south, menu, east).
- **Result:** not run by hand
- **Evidence:** what looked wrong, with the window size

## VAL-PIR-20 — The bar follows the last device

- **Status:** pending
- **Related implementation:** `PIR-4`
- **Requires:** none
- **Procedure:** In console mode press a key, then a pad button, then a key again.
- **Pass condition:** the hint bar changes each time with a short fade (none under reduced motion), never flickers while one device keeps being used.
- **Result:** not run by hand
- **Evidence:** what looked wrong, with the window size

## VAL-PIR-21 — Covers fill in by themselves

- **Status:** pending
- **Related implementation:** `PIR-4`
- **Requires:** none
- **Procedure:** Put `api_key = "…"` (the author's own key) in `~/.config/pirita/steamgriddb.toml`, start Pirita with programs that have no cover.
- **Pass condition:** covers appear one at a time without moving the names, the most voted grid of each game; a program that already has a cover or was chosen by hand keeps it; the key never shows in `ps`, the journal or any dialog.
- **Result:** not run by hand
- **Evidence:** what looked wrong, with the window size

## VAL-PIR-22 — Cambiar portada

- **Status:** pending
- **Related implementation:** `PIR-4`
- **Requires:** none
- **Procedure:** On a program page open the more-actions menu and choose the change-cover entry, search another name, pick a thumbnail and confirm it; then choose a file from disk; then remove the cover.
- **Pass condition:** each action changes the cover as named; a chosen or removed cover is not replaced by the automatic search after a restart.
- **Result:** not run by hand
- **Evidence:** what looked wrong, with the window size

## VAL-PIR-23 — No key and no network

- **Status:** pending
- **Related implementation:** `PIR-4`
- **Requires:** none
- **Procedure:** Rename `steamgriddb.toml` away and open the dialog; restore it with a wrong key; then cut the network and press `"Reintentar"`.
- **Pass condition:** the dialog shows its own message for each state (no key, key rejected, offline) and `"Elegir archivo…"` still works; with a wrong key no search repeats until the file changes.
- **Result:** not run by hand
- **Evidence:** what looked wrong, with the window size

## VAL-PIR-24 — Footer labels at the largest text size

- **Status:** pending
- **Related implementation:** `PIR-4`
- **Requires:** none
- **Procedure:** Set the text size to `"Muy grande"` and open Pirita, Turmalina and Fluorita.
- **Pass condition:** the add button at the foot of each side list ends in `…` when its label does not fit, and nothing is clipped without it.
- **Result:** not run by hand
- **Evidence:** what looked wrong, with the window size

## VAL-PIR-25 — The library filter below 800 px

- **Status:** pending
- **Related implementation:** `PIR-4`
- **Requires:** none
- **Procedure:** Narrow Pirita until the library area is under 800 px (about 1000 px of window) and open the library.
- **Pass condition:** a filter button sits beside the search field; it opens a menu with the three filters of the wide control, the active one marked; choosing one filters the grid; wider than that the segmented control is back.
- **Result:** not run by hand
- **Evidence:** what looked wrong, with the window size

## VAL-PIR-26 — An isolated game stays open

- **Status:** pending
- **Related implementation:** `PIR-5`
- **Requires:** none
- **Procedure:** With `"Aislar el programa"` on, press `"Jugar"` on Factorio, on Hearts of Iron IV and on a program of `Juegos O`.
- **Pass condition:** each game opens its window, reaches its menu and stays open until it is closed.
- **Result:** not run by hand
- **Evidence:** the program that closed by itself and after how many seconds

## VAL-PIR-27 — A bottle lists every program, launchers included

- **Status:** pending
- **Related implementation:** `PIR-6`
- **Requires:** none
- **Procedure:** Open Pirita, open the bottle `Juegos Local`, scroll to the end of its programs and press `"Jugar"` on `Hearts of Iron IV Launcher`.
- **Pass condition:** eight programs are listed, each launcher has its own row and there is no trailing count of hidden ones; the launcher opens.
- **Result:** not run by hand
- **Evidence:** the program missing from the list or the launcher that did not open

## VAL-PIR-28 — Runners: update, copy and delete one in use

- **Status:** pending
- **Related implementation:** `PIR-7`
- **Requires:** none
- **Procedure:** In the runners page, update a runner that came from Bottles, press `"Copiar a Pirita"` on a Steam runner, and delete a runner that programs use.
- **Pass condition:** the update is offered for the Bottles copy; the Steam copy can be deleted; the deletion asks where the programs go, moves them and they still start with their saves
- **Result:** not run by hand
- **Evidence:** the runner, and the program that did not start or lost its save

## VAL-PIR-29 — Every bottle setting, variables and overrides

- **Status:** pending
- **Related implementation:** `PIR-7`
- **Requires:** none
- **Procedure:** On a bottle page change one setting of each card, add and remove one variable and one DLL override there and on a program, and start a program.
- **Pass condition:** each change is kept after reopening Pirita; the program sees the bottle's entries and its own
- **Result:** not run by hand
- **Evidence:** the setting that reverted or did not reach the game

## VAL-PIR-30 — Create, rename, duplicate and delete an environment

- **Status:** pending
- **Related implementation:** `PIR-7`
- **Requires:** none
- **Procedure:** Create an environment from the side list, rename it, duplicate it, then delete the copy; remove one program with `"Quitar de Pirita"`.
- **Pass condition:** the new one has a working prefix; renaming keeps its programs; the deletion names the programs and size and leaves the original intact; the removed game's files stay
- **Result:** not run by hand
- **Evidence:** the action and what was on disk afterwards

## VAL-PIR-31 — Wine's own tools

- **Status:** pending
- **Related implementation:** `PIR-7`
- **Requires:** none
- **Procedure:** Open `winecfg`, `regedit` and `uninstaller` from the `"HERRAMIENTAS"` card of a bottle.
- **Pass condition:** each opens on that bottle's prefix, only one at a time, and closing it frees the buttons
- **Result:** not run by hand
- **Evidence:** the tool that did not open

## VAL-PIR-32 — Traer de Bottles keeps every save

- **Status:** pending
- **Related implementation:** `PIR-7`
- **Requires:** none
- **Procedure:** With Bottles closed, pick `"Traer de Bottles"` on a bottle you still play in Bottles, then start the game in Pirita. Repeat once with a game open in Bottles.
- **Pass condition:** the newer save appears in Pirita; a save newer in Pirita stays and is counted; the backup folder named in the result holds what there was; with Wine running in Bottles it refuses
- **Result:** not run by hand
- **Evidence:** the game, the file and both dates

## VAL-PIR-33 — One pad inside the sandbox in Xbox mode

- **Status:** pending
- **Related implementation:** `TUR-3`
- **Requires:** Turmalina's `"Modo Xbox"` on before the game starts, a program
  with `"Aislar el programa"` on, the DualSense connected (try USB and
  Bluetooth)
- **Procedure:** start the game and open its controller settings; then turn the
  mode off, start it again and look once more
- **Pass condition:** with the mode on the game lists one Xbox 360 pad and no
  DualSense; with it off it lists the DualSense as before
- **Result:** not run by hand
- **Evidence:** the pads the game listed, and the connection used

## VAL-PIR-34 — PS goes to the games

- **Status:** pending
- **Related implementation:** `PIR-8`
- **Requires:** a DualSense, two Pirita games, Melibea running
- **Procedure:** start one game and press PS; press PS again; press PS, open the other game with ✕, then press PS over it; try PS twice quickly
- **Pass condition:** the first press freezes the game and opens console mode with it first and `"En pausa"`, with no strip; the second resumes it; over the second game PS pauses that one; a quick double press does not leave it running behind the console
- **Result:** not run by hand
- **Evidence:** the games, and what each press showed

## VAL-PIR-35 — The window waits in the bar

- **Status:** pending
- **Related implementation:** `PIR-8`
- **Requires:** Celestina's shell with its tray
- **Procedure:** open a game; click Pirita's icon twice; open its menu; turn off `"Ocultar al abrir un juego"` and open another game; close every game; restart the shell while the window is hidden
- **Pass condition:** the window hides once the game runs, the icon opens and hides it, the menu lists each game with its state, the preference is kept after quitting, the window returns when no game is live, and it is never left hidden without an icon
- **Result:** not run by hand
- **Evidence:** what the menu listed, and after the restart

## VAL-PIR-36 — The strip follows the game's screen

- **Status:** pending
- **Related implementation:** `PIR-8`
- **Requires:** two monitors
- **Procedure:** start a game on one monitor, move the pointer to the other, press `Mod+B` then `S`
- **Pass condition:** the strip appears on the game's monitor
- **Result:** not run by hand
- **Evidence:** the two monitors

## VAL-PIR-37 — PlayStation glyphs on Turmalina's pad

- **Status:** pending
- **Related implementation:** `PIR-8`
- **Requires:** Turmalina's `"Modo Xbox"` on
- **Procedure:** move through console mode with the DualSense
- **Pass condition:** the hints show PlayStation glyphs, and PS still answers
- **Result:** not run by hand
- **Evidence:** the hint bar

## VAL-PIR-38 — PS opens console mode from the window

- **Status:** pending
- **Related implementation:** `PIR-9`
- **Requires:** a gamepad with a Guide button, no game running
- **Procedure:** with the Pirita window focused, press PS; then press it with
  another window focused, and again after `"Ocultar en la barra"`
- **Pass condition:** only the first press opens console mode
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-39 — Covers stay while sizes change

- **Status:** pending
- **Related implementation:** `PIR-9`
- **Requires:** programs with covers
- **Procedure:** move along console mode's shelf, then resize the Pirita window
- **Pass condition:** no cover turns into the gamepad glyph
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-40 — PS shows console mode over the frozen game

- **Status:** pending
- **Related implementation:** `PIR-10`
- **Requires:** a gamepad with a Guide button and a game
- **Procedure:** start a game, press PS; move along the shelf; press PS again; then PS and ○; then PS and ✕ on the frozen game. Repeat with PS twice quickly, and with the game on the second monitor
- **Pass condition:** the game freezes and stays as the background, darkened, on its own screen; the Pirita window does not come up; PS, ○ and ✕ on it each resume it; one press does one thing
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-41 — Options inside console mode

- **Status:** pending
- **Related implementation:** `PIR-10`
- **Requires:** a paused game and a second program
- **Procedure:** over a paused game open `"Opciones"` with the menu button and go through `"Entorno"`, `"Runner"`, `"Cambiar portada"` and the row that hands off to the window; repeat from the window's console mode
- **Pass condition:** each level opens inside console mode and ○ goes back one; a runner or cover chosen stays chosen; over the game `"Hacer suelto"` is not offered
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-42 — "Abriendo…" while a game starts

- **Status:** pending
- **Related implementation:** `PIR-10`
- **Requires:** one Proton game, and one in Wayland mode if there is one
- **Procedure:** start it from the window, from console mode and from console mode over another paused game; start one more and press `"Cancelar"` before its window shows
- **Pass condition:** button and tile say `"Abriendo…"` and turn until the game's window appears, not before and not long after; over a game the layer goes then; `"Cancelar"` closes it
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-43 — A game that does not open says why

- **Status:** pending
- **Related implementation:** `PIR-10`
- **Requires:** a program whose executable ends at once, or whose runner was removed
- **Procedure:** start it from console mode and from its page
- **Pass condition:** the button returns to `"Jugar"` and the line under it gives the reason the game did not open
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-44 — Keyboard and mouse on console mode and the frozen screen

- **Status:** pending
- **Related implementation:** `PIR-10`
- **Requires:** two monitors, keyboard, mouse, gamepad, and a game that captures the mouse
- **Procedure:** with the pointer on the other monitor, freeze the game with PS; without touching the mouse press the arrows and Escape. Freeze it again and do everything with the mouse alone: move, scroll, open the options, go back one level, resume. Then alternate pad, keyboard and mouse, and repeat from the window's console mode and with `Mod+B` then `S`
- **Pass condition:** the keyboard works at once on the frozen screen and on the strip, the pointer shows and clicks there, and the hint bar changes to whatever was used last
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-45 — The keyboard survives a change of focus

- **Status:** pending
- **Related implementation:** `PIR-11`
- **Requires:** a running game and two outputs
- **Procedure:** freeze the game with PS, move the focus to the other output and back with the
  keyboard, then use the arrows and Enter without touching the gamepad or mouse; repeat with the
  `Mod+B` `S` strip
- **Pass condition:** the keys answer at once
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-46 — A shell script is added and played

- **Status:** pending
- **Related implementation:** `PIR-12`
- **Requires:** a `.sh` file with execute permission that opens a window
- **Procedure:** add it as a program, look at its tile and page, press `"Jugar"`, close it
- **Pass condition:** the tile shows `Linux`, the page says `"Programa de Linux"` and has no environment or runner; the program opens, its time counts and `"Cerrar"` closes it
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-47 — An AppImage is added and played, also in console mode

- **Status:** pending
- **Related implementation:** `PIR-12`
- **Requires:** an `.AppImage` game or program
- **Procedure:** add it, play it from the window and from console mode, open its options there
- **Pass condition:** it starts from both, its options show no environment or runner, and `"Abriendo…"` ends when its window shows
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-48 — A file without execute permission

- **Status:** pending
- **Related implementation:** `PIR-12`
- **Requires:** a `.sh` or AppImage without `+x`
- **Procedure:** add it and press `"Jugar"`, look at the file's permissions, then press `"Dar permiso y jugar"`
- **Pass condition:** a card says the file has no execute permission; the permission changes only on the button, and the program then opens
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-49 — PS freezes a native game

- **Status:** pending
- **Related implementation:** `PIR-12`
- **Requires:** the gamepad and a native game, with the new Melibea installed and restarted
- **Procedure:** play it, press PS, wait, resume
- **Pass condition:** the game freezes under console mode and resumes; its paused time is not counted
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-50 — A native program isolated

- **Status:** pending
- **Related implementation:** `PIR-12`
- **Requires:** a native program inside a folder of its own in the home
- **Procedure:** turn on `"Aislar el programa"`, play it, make it list the home; then turn `"Red"` off and play again
- **Pass condition:** it sees its folder, the chosen folders and `home` inside its folder as its home, nothing else; without `"Red"` it has no network
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-51 — Xbox mode for a Windows game

- **Status:** pending
- **Related implementation:** `PIR-13`
- **Requires:** `turmalinad` restarted, a DualSense connected, Turmalina's Xbox mode off, Steam closed
- **Procedure:** set `"Mando"` to `"Xbox"` on a Windows game, play it, then close it
- **Pass condition:** the game shows Xbox buttons and sees one pad; after closing, Turmalina's Xbox mode is off again and Turmalina's stored setting never changed
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-52 — Xbox mode for a Linux program

- **Status:** pending
- **Related implementation:** `PIR-13`
- **Requires:** as `VAL-PIR-51`, with a native program
- **Procedure:** set `"Mando"` to `"Xbox"`, play it, then close it
- **Pass condition:** the program sees an Xbox pad; after closing the pad is back as before
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-53 — DualSense over Turmalina's Xbox mode

- **Status:** pending
- **Related implementation:** `PIR-13`
- **Requires:** `turmalinad` restarted, a DualSense connected, Turmalina's Xbox mode on
- **Procedure:** set `"Mando"` to `"DualSense"` on a game, play it, then close it
- **Pass condition:** the game sees the DualSense; after closing, Xbox mode is on again
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-54 — A killed watcher gives the pad back

- **Status:** pending
- **Related implementation:** `PIR-13`
- **Requires:** as `VAL-PIR-51`
- **Procedure:** play a game with `"Mando"` on `"Xbox"`, then kill its `pirita --run` process by pid
- **Pass condition:** within a second the Xbox mode is back as before
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-55 — Two games with different controller modes

- **Status:** pending
- **Related implementation:** `PIR-13`
- **Requires:** as `VAL-PIR-51`, with two games
- **Procedure:** play one with `"Mando"` on `"Xbox"`, start another on `"DualSense"`, close the second and go back to the first
- **Pass condition:** the first game still takes the pad; if it needs a restart, record it as a failure
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-56 — Scripts before and after a game

- **Status:** pending
- **Related implementation:** `PIR-14`
- **Requires:** a game and two `.sh` files of yours that append a line to a log
- **Procedure:** choose them as `"Antes de jugar"` and `"Al cerrar"`, play, then close the game; do it with a Windows game and with a native one
- **Pass condition:** the first line is written before the game opens and the second after it closes, also after `"Cerrar el juego"`
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-57 — A before script that fails

- **Status:** pending
- **Related implementation:** `PIR-14`
- **Requires:** as `VAL-PIR-56`, with a script that runs `exit 1`
- **Procedure:** play; read the card; press `"Jugar sin el script"`; repeat from console mode with the gamepad
- **Pass condition:** the game does not open and the card names the script and the code; the button opens it that once
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-58 — A script an isolated game could change

- **Status:** pending
- **Related implementation:** `PIR-14`
- **Requires:** an isolated game
- **Procedure:** choose a script inside the game's folder and play
- **Pass condition:** the game does not open and the card says it could change the script; moving the script elsewhere fixes it
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-59 — The gamepad after leaving and returning

- **Status:** pending
- **Related implementation:** `PERF-1`
- **Requires:** a gamepad connected
- **Procedure:** press Guide with the window focused; leave the console; focus another window and return; open a game, pause it with Guide and resume
- **Pass condition:** the console opens and answers the pad at once each time, the paused strip answers it, and the game alone does while it plays
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-60 — The frozen screens stay with their game's workspace

- **Status:** pending
- **Related implementation:** `PIR-15`
- **Requires:** a game running and a second workspace
- **Procedure:** pause the game with `Mod+B S`, switch to another workspace and back; repeat after pausing it with PS
- **Pass condition:** the strip and console mode are absent on the other workspace, which takes the keyboard as usual, and both are back on return with keyboard and pad working
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-61 — Adding a program while a game runs

- **Status:** pending
- **Related implementation:** `PIR-16`
- **Requires:** a game running from Pirita
- **Procedure:** open the add dialog, choose an executable and leave the dialog open for a minute before confirming
- **Pass condition:** the dialog stays until confirmed or cancelled, and the program appears in the chosen environment
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-62 — Adding and installing from an environment

- **Status:** pending
- **Related implementation:** `PIR-17`
- **Requires:** an environment, a Windows executable and an installer
- **Procedure:** on the environment's page press the add button and pick the executable; go back, press the install button and pick the installer
- **Pass condition:** the first is added to that environment with no dialog and its page opens; the second runs inside that environment and offers what it installed
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-63 — A program shows the icon of its executable

- **Status:** pending
- **Related implementation:** `PIR-18`
- **Requires:** a program with no cover
- **Procedure:** open the library and the program's environment
- **Pass condition:** the tile shows the icon the executable carries
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-64 — Going to Pirita from a frozen game leaves Pirita usable

- **Status:** pending
- **Related implementation:** `PIR-19`
- **Requires:** `PIR-19` landed and deployed, and a game started after that
- **Procedure:** freeze the game, choose `"Ir a Pirita"`, use Pirita, then go back to the game's window
- **Pass condition:** nothing covers Pirita; on the game's window the strip shows again
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-65 — Program rows and renaming

- **Status:** pending
- **Related implementation:** `PIR-20`
- **Requires:** `PIR-20` landed and deployed, Pirita reopened
- **Procedure:** open an environment with programs with and without cover; open one program, rename it with the pencil and with F2, cancel once with Esc
- **Pass condition:** each row shows the icon at one size over its blurred cover and reads well; the new name shows in the list; a click inside the field does not close it
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-66 — Clicking in a dialog's field keeps the dialog

- **Status:** pending
- **Related implementation:** `PIR-21`
- **Requires:** `PIR-21` landed and deployed, Pirita reopened
- **Procedure:** open the arguments, new environment and cover search dialogs; click inside each field, then press Enter
- **Pass condition:** the click only places the caret; Enter submits
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-67 — Hiding games

- **Status:** pending
- **Related implementation:** `PIR-22`
- **Requires:** `PIR-22` landed and deployed, Pirita reopened
- **Procedure:** hide a game with a right click, look at the library, its environment, search and console mode; open the hidden view in each and show it again
- **Pass condition:** the hidden game appears only in the hidden views and comes back where it was
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-68 — Hiding per section and empty lists

- **Status:** pending
- **Related implementation:** `PIR-23`
- **Requires:** `PIR-23` landed and deployed, Pirita closed and reopened
- **Procedure:** hide a game in the library and look at its environment and console mode; hide every game of an environment; open an environment with no programs
- **Pass condition:** the game leaves only the list it was hidden in; an empty list shows its notice and its buttons work
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-69 — Closing a game from the window

- **Status:** pending
- **Related implementation:** `PIR-24`
- **Requires:** `PIR-24` landed and deployed, Pirita closed and reopened
- **Procedure:** with a saved game running, press the red button on its row, cancel, then confirm; repeat from its page and the context menu, with one game running and one paused
- **Pass condition:** cancelling leaves the game; confirming ends it within about ten seconds and the play button returns
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-70 — The game's monitor

- **Status:** pending
- **Related implementation:** `PIR-25`
- **Requires:** `PIR-25` landed and deployed, Pirita closed and reopened
- **Procedure:** choose a monitor for an environment, focus another one and play; repeat with a program's own monitor, with a launcher and with `"El enfocado"`
- **Pass condition:** the launcher and the game end on the chosen monitor, full screen survives, and no window of another program moves
- **Result:** not run by hand
- **Evidence:** —

## VAL-PIR-71 — Adding by dropping files

- **Status:** pending
- **Related implementation:** `PIR-26`
- **Requires:** `PIR-26` landed and deployed, Pirita and Siderita closed and reopened
- **Procedure:** drag an executable from Siderita onto an environment's page, onto a sidebar environment and onto the library; drag two at once; drag a folder; drag a file within Siderita
- **Pass condition:** each executable is added where it was dropped, the folder gets the notice, and Siderita's drop capsule looks as before
- **Result:** not run by hand
- **Evidence:** —
