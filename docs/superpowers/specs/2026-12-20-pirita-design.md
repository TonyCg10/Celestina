# Pirita: design

Date 2026-12-20. The author approved every decision below in the planning session of that day.
Plan: [`docs/superpowers/plans/2026-12-20-pirita-plan.md`](../plans/2026-12-20-pirita-plan.md).

## Why

The author runs Windows games outside Steam through Bottles (Flatpak, GTK) and installs runners with
ProtonPlus (Flatpak, Vala) and `~/.local/bin/winetricks`. All three are foreign to a suite that is
now pure Rust on Wayland. Bottles also ties the runner to the whole bottle, so a program that needs
another runner forces a second bottle (`Juegos-DW`, `Juegos-O` exist only for that). Melibea M12
already freezes games; nothing draws the game's identity over a frozen game, and no gamepad button
reaches it.

Pirita is the suite's centre for everything that is not Steam: bottles, loose programs, runners,
components, dependencies, play time, a console mode and the pause screen.

Done = the day Pirita lands, the author uninstalls Bottles, ProtonPlus and `~/.local/bin/winetricks`
and loses nothing.

## References

- Approved preview v2 (2026-12-20): `/home/toni/CODIGO/previews/2026-12-20-pirita/index.html`
  (built by `build.py` from `template.html`; v1 kept as `index-v1.html`). Approved variants: 1A,
  2A, 3, 4, 5, 7A, 7C, icon 8B (preview v3). Not chosen: 1B, 2B, 6A, 6B, 6C, 7B, 8A, 8C. No screenshots under `docs/evidence/`: the
  only browser on the machine without GPU renders no backdrop blur, so captures would not be
  faithful. The HTML is the reference.
- Material: [`2026-12-20-liquid-glass-material-design.md`](2026-12-20-liquid-glass-material-design.md)
  (v27). Pirita adds no material value.
- Melibea M12 standby: `/home/toni/CODIGO/MELIBEA/ROADMAP.md` §M12,
  `/home/toni/CODIGO/MELIBEA/docs/superpowers/specs/2026-11-17-melibea-standby-design.md`,
  `/home/toni/CODIGO/MELIBEA/PROTOCOL-V3.md`.
- Research notes (not authority): `/home/toni/CODIGO/docs/notas/app-juegos-notas.md`.

## Facts found on the author's machine (2026-12-20)

| Fact | Consequence |
|---|---|
| Bottles Flatpak data: `~/.var/app/com.usebottles.bottles/data/bottles/` with `bottles/{Juegos,Juegos-DW,Juegos-O}`, `runners/{Proton-CachyOS Latest,Proton-GE Latest,soda-11.0-10}`, `dxvk/dxvk-3.1.1`, `vkd3d/vkd3d-proton-3.1`, `library.yml` | The import source |
| Bottles runs Proton builds as plain wine: `use_steam_runtime: false`, `use_runtime: false` | The launch path copies that (Approach 1a) |
| Bottles already has per-program overrides (`null` = inherit) for dxvk, gamescope, fsr…, but not for the runner | Pirita's inheritance covers the runner too |
| Games live outside the prefixes (`/mnt/wd4t/JUEGOS/...`, ntfs3); prefixes 17 G, 2.9 G, 3.2 G | Import copies prefixes, never game folders |
| `~/.var/app` and `~/.local/share` are the same btrfs subvolume | Import is a reflink copy: instant, no extra space, Bottles untouched |
| `grids/*.png` (600×900 covers) and `icons/*.png` per bottle; `library.yml` maps program id → thumbnail | Covers come from the import |
| Steam is Flatpak (`com.valvesoftware.Steam`) | Steam stays out of Pirita (author) |
| Host has `gamescope`, `mangohud`, `gamemoderun`, `wine` (wine-10.0-20260425 CachyOS), `cabextract` (`~/.local/bin`), `unzip`, `7z`, `curl`, `tar` | External tools, checked at start |
| Melibea separates a game into `app-melibea-game-<pid>.scope` at suspend and recognises Wine/Proton games by environment (`WINESERVERSOCKET`), no rule needed | Pirita creates no systemd scope; `register_unit` is not needed |
| The suite's Melibea client is `celestina-rs/crates/celestina-shell/src/melibea.rs`, v1/v2 only | Extracted into a shared crate with v3 |
| `evdev 0.13` (magnetitad), `sha2`, `toml`, `serde_json`, `zbus`, `rustix`, `flate2` are already in the suite's lockfiles; no YAML reader, no HTTP client | One new dependency: a YAML reader |

## Goals

- Import every Bottles bottle with its programs, settings, dependencies record, runners, components
  and covers; Bottles keeps working until the author removes it.
- Bottles and loose programs; every program setting either inherits the bottle's value or is its own,
  runner and Wayland driver included.
- Launch exactly as Bottles does today (runner's `wine`, prefix, components, wrappers).
- Runners and components: detect, download from a catalogue of sources, verify, install, show usage,
  remove unused ones, offer updates with a prefix copy first.
- Dependencies through winetricks, which Pirita downloads and runs itself.
- Play time without frozen time; window library (1A) and fullscreen console mode (7A).
- Pause: Melibea freezes, Pirita shows the control centre (7C) over the frozen game.
- Gamepad: navigation in console mode and control centre; Guide toggles the pause of the running game.

## Non-goals

- Steam games, Steam launch options, a compatibility tool, `localconfig.vdf` (author: Steam stays out).
- Heroic, Lutris, GOG, Epic.
- A dependency installer of its own (winetricks does it); the Steam Linux Runtime and `proton run`.
- SteamGridDB or any online art; wide hero images.
- Guide with no game and no Pirita window running (needs a resident process).
- Light theme (the liquid glass design excludes it).
- Moving a program between prefixes automatically; merging `Juegos-DW` into `Juegos`.
- Any change to Melibea or the niri fork.

## Anti-goals

- Deleting or modifying anything under Bottles' data, `~/.local/bin`, Steam's folders or a game folder.
- A runner installed without a verified checksum when its source publishes one.
- A prefix changed by a runner switch or update without a copy taken first when Pirita offers one.
- Counting frozen time as played.
- A setting whose effective value the person cannot see.

## Approaches (chosen by the author, 2026-12-20)

| Question | Options | Chosen |
|---|---|---|
| Launch path | (a) runner's `wine` + `WINEPREFIX`, as Bottles; (b) `proton run` in the Steam Linux Runtime, as umu | (a): imports need no conversion, every runner family takes one path, matches what works today. Lost: GE's automatic protonfixes, unused today |
| Dependencies | (a) winetricks, downloaded and run by Pirita; (b) own installer and catalogue | (a): one script, maintained upstream; Pirita gives the searchable list and the record |
| Pause card and play time | (a) a small watcher per running game; (b) a resident daemon; (c) the shell draws it | (a): alive exactly while a game runs, no shell change |
| Library | (A) PS5-like library in the window; (B) window to manage plus a fullscreen console mode; (C) console mode only | (B) |
| Gamepad and Guide | now; later | now |
| App icon | 8A pyrite cube; 8B gold gamepad; 8C white gamepad with a cube | 8B: says "games" at a glance, gold is the pyrite, reads at 32 px. Source: `previews/2026-12-20-pirita/icon-B.svg` on the suite's shared tile |
| YAML reader for the import | `yaml-rust2`; `serde_yaml` (archived); `saphyr` (pre-1.0) | `yaml-rust2` (MIT/Apache-2.0, pure Rust, maintained), read-only, import only |

## Model (`pirita-core`, pure)

- **Bottle**: slug, display name, prefix path, `Settings` (every value set), installed dependencies
  (winetricks verbs plus Bottles names kept as imported), Windows version, `last_wine` (the
  `wine --version` string of the last runner that started in the prefix).
- **Program**: id (UUID, kept from Bottles), name, executable path, working directory (default: the
  executable's folder), arguments, cover path, secondary executables (a launcher), home: `Bottle(slug)`
  or `Loose` (own prefix and own `Settings`, every value set).
- **Settings**: one struct, each field `Setting<T> = Inherit | Own(T)` in a program, plain `T` in a
  bottle or loose program. `resolve(bottle, program) -> Effective`. Fields (Bottles keys in brackets):
  runner; Wayland driver [`wayland`]; DXVK version or off [`dxvk`]; VKD3D-Proton version or off
  [`vkd3d`]; dxvk-nvapi [`dxvk_nvapi`]; LatencyFleX [`latencyflex`]; FSR and sharpening [`fsr`,
  `fsr_sharpening_strength`]; frame-rate limit [`frame_rate_limit`]; discrete GPU [`discrete_gpu`];
  sync [`sync`]; gamemode; MangoHud [`mangohud`]; gamescope and its sizes, fps, scaling, borderless,
  fullscreen, extra options [`gamescope*`]; virtual desktop and size [`virtual_desktop*`];
  environment variables (merged by key, program wins); DLL overrides (merged by DLL, program wins).
  A Bottles key not in this list is imported into an `unmapped` record shown read-only under Avanzado
  and has no effect.
- **Downgrade check**: choosing a runner whose wine version is older than the prefix's `last_wine`
  returns a warning with two answers: cancel, or make the program loose (copy of the prefix).
- **Wine version** of a runner: `<wine> --version`, a child bounded to 5 s, cached by path and
  modification time; read-only runners too (builder's call).
- **Runner**: id, family (`Proton` = a Proton tree run as wine, `Wine`), path to its `wine`, wine
  version, source (`Pirita`, `Bottles` copy, `Steam` read-only, `System` read-only).
- **Component**: kind (DXVK, VKD3D-Proton, dxvk-nvapi, LatencyFleX, winetricks), version, path.
- **Catalogue source**: name, kind, forge (`github` or `gitlab`), repository, asset pattern, checksum
  asset pattern or none, family. Defaults compiled in; `~/.config/pirita/catalogue.toml` adds or
  overrides entries.
- **Play session**: program id, start, end, paused seconds.

## Storage

| What | Where |
|---|---|
| Bottle | `~/.local/share/pirita/botellas/<slug>/{pirita.toml,prefix/}` |
| Loose program | `~/.local/share/pirita/sueltos/<slug>/{pirita.toml,prefix/}` |
| Runners | `~/.local/share/pirita/runners/<id>/` |
| Components | `~/.local/share/pirita/components/<kind>/<version>/` |
| winetricks | `~/.local/share/pirita/tools/winetricks-<version>` |
| Covers | `~/.local/share/pirita/art/<program-id>.<ext>` |
| Play sessions | `~/.local/state/pirita/sessions.tsv` (append-only, one bounded line per session) |
| Prefix copies | `~/.local/share/pirita/copias/<slug>-<UTC stamp>/` (reflink) |

`pirita.toml` carries `schema = 1`; unknown keys are kept on rewrite. Every rewrite goes to a
temporary file in the same folder, then rename.

## Flows

1. **First start.** Check host tools (`cabextract`, `unzip`, `7z`, `curl`, `tar`, `wine` optional):
   a missing one is named on the runners page and blocks only what needs it. Find Bottles (Flatpak
   path, then `~/.local/share/bottles`). If found and Pirita has no bottles, open import (5).
2. **Import.** Per chosen bottle: reflink-copy the bottle folder to `prefix/` (excluding
   `bottle.yml*`, `grids`, `icons`, `cache`), map `bottle.yml` to `pirita.toml`, copy covers and icons
   to `art/`. A program named `<X> Launcher` (or `bootstrapper-v2`) whose folder matches another
   program's becomes that program's secondary executable. Runners and DXVK/VKD3D folders used by a
   chosen bottle are reflink-copied into Pirita's folders. Nothing under Bottles' data changes. A copy
   that fails leaves no partial bottle behind. **Not on the same btrfs** (builder's call): the reflink
   fails, and the import plate says the real size, checks free space and asks before a real copy, which
   is cancellable and removes its partial folder.
3. **Play.** The window (or console mode) starts `pirita --run <program-id>` detached (`setsid`).
   The watcher resolves the effective settings, installs missing DXVK/VKD3D DLLs into the prefix
   (as Bottles does), builds the command (see "Launch command"), starts it with `PIRITA_RUN=<token>`
   in its environment and records `last_wine`. **Liveness** (builder's call): every 2 s the watcher
   scans `/proc/*/environ` of the user's processes (bounded: 4 KiB read per process, 4096 processes)
   for the token. The session ends after two scans in a row find no token process other than
   `wineserver`. Launchers that start the real game and exit are covered, because children inherit
   the environment.
4. **Pause.** `Mod+B` then `S` (niri bind, existing) or Guide (see Gamepad): Melibea suspends the
   focused game. **Attribution without a Melibea change** (builder's call): Melibea moves frozen games
   into `app-melibea-game-*.scope`, so a token process whose `/proc/<pid>/cgroup` names such a scope,
   and whose cgroup's `cgroup.events` reads `frozen 1`, means *this* game is paused. The watcher
   subscribes to Melibea v3. The entry added to the `suspended` list at the moment its cgroup froze is
   its window id (no new entry, or more than one: the watcher picks none, shows the card and sends
   `resume` with the id it learns at the next list change, or with `toggle_suspend` on `null` as a last
   resort). While paused it shows the control centre on an overlay layer surface and counts paused time
   from the frozen state, so a pause by bind, by Guide or by `standby_after` all count. `"Seguir"` sends
   `resume` with the window id. `"Cerrar el juego"` asks to confirm, then `resume`, `SIGTERM` to the
   token's processes, `SIGKILL` after 10 s, and `wineserver -k` with that prefix when no other Pirita
   program uses it. `"Ir a Pirita"` opens console mode through the single-instance hand-off; the game
   stays paused.
5. **New program.** `"Añadir programa"`: an installer or an installed `.exe`; into a bottle or loose.
   Loose creates a fresh prefix with the chosen runner (`wineboot -u`), nothing else. An installer runs
   in the prefix; when it exits Pirita lists `.lnk` files new under the prefix's Start Menu and
   proposes their targets as the program's executable.
6. **Dependencies.** Searchable list of winetricks verbs with Spanish names for the common ones;
   install runs Pirita's winetricks with `WINEPREFIX` and `WINE` of the effective runner, one verb at a
   time, progress per verb, record on success.
7. **Runners.** Installed (usage count, source, delete when unused and not read-only), available
   (from the catalogue: forge releases API through `curl`), downloads with progress and cancel,
   checksum verified before extraction, extraction by `tar` into a staging folder whose tree is
   verified, then renamed into place. A newer release of an installed source: «Copiar prefijos y
   pasar» copies the affected prefixes, then switches the bottles and programs that used the old one.
8. **Console mode.** `pirita --consola` or the window's gamepad button: fullscreen, 7A layout,
   keyboard and gamepad navigation, `"Gestionar"` returns to the window.

## Launch command

The mapping of each setting to environment, wrappers, DLL overrides and prefix files copies Bottles'
behaviour for the same `bottle.yml` keys. The exact table is in the plan ("Launch mapping"), from
Bottles' `winecommand.py` and component managers (read for data only; Bottles is GPL-3.0, Pirita copies
no code). Order: `gamescope [opts] --` → `gamemoderun` → `mangohud` → `<runner>/bin/wine` (or
`files/bin/wine` for a Proton tree) `<exe> <args>`, cwd the program's working directory.

## Gamepad

- `evdev` (no grab): devices whose key capabilities include `BTN_SOUTH` or `BTN_MODE`; hot-plug by
  `inotify` on `/dev/input`. Access comes from systemd's `uaccess` for the active seat; no group or
  udev rule.
- Navigation: D-pad and left stick (dead zone, key repeat 400 ms then 80 ms) → arrows; `BTN_SOUTH`
  → Enter; `BTN_EAST` → Esc; `BTN_START` → Menu.
- Guide (`BTN_MODE`): one process owns it at a time, the holder of an `flock` on
  `$XDG_RUNTIME_DIR/pirita/guide.lock`; every watcher and the console mode wait for it, so the most
  recent holder that is still alive answers (builder's call). A press: if a Pirita game is paused,
  resume the one paused last (its known window id); otherwise `toggle_suspend` on `null`, the focused
  window, which Melibea refuses with `not_a_game` for anything that is not a game. A Steam game in
  focus is paused too, with no control centre, because no watcher knows it. With no game and no
  console mode running nothing listens. The game also receives the press.

## Screens (approved preview)

- Window 1200×740 default; side list (Biblioteca, BOTELLAS…, Sueltos, Runners, Componentes); top bar
  with the gamepad button `"Modo consola"`.
- 1A library grid: covers 149×224, states `"En pausa"`, `"Jugando"`, hover shows Jugar, focus ring,
  fallback exe icon (the program's icon from the import, or `gamepad-2`).
- 2A program page: header with cover 96×144, `"Jugar"`, `"Abrir carpeta"`; plates LANZAMIENTO,
  RENDIMIENTO, Avanzado (fold); every row says `"Como la botella"` or carries `"Propio"` with «Volver a
  como la botella»; downgrade warning plate.
- 3 bottle page with PROGRAMAS, LANZAMIENTO, DEPENDENCIAS (progress row), `"Instalar dependencias"`
  modal (liquid only, scrim).
- 4 runners page (update plate, `"INSTALADOS"`, `"DISPONIBLES"` with progress and checksum error, `"ORÍGENES"`);
  components page of the same shape.
- 5 import plate with bottles, runners and components, the btrfs note and the tools check.
- 7A console mode at the output's size: row of 176 px tiles (focused 248), cover-blur background,
  title 88, primary action (Jugar / Seguir / Ir al juego), three cards, key hints.
- 7C control centre: strip 292 high, 64 from the edges, four cards (game with `"Seguir"`, time,
  `"Cerrar el juego"`, `"Ir a Pirita"`); keyboard exclusive while shown.
- Motion: tile focus 250 ms standard curve; background crossfade 350 ms; control centre entrance
  350 ms standard, exit the universal 150 ms to 0.9; reduced motion: fades only.

## Constraints

- The Celestina shell is active (no halt in `AGENTS.md`); moving its Melibea module into a shared
  crate is part of this program's landing.

- Pure domain in `celestina-rs/crates/pirita-core`; IO, processes, Wayland, evdev and views in
  `pirita/src`. The Melibea protocol moves to `celestina-rs/crates/melibea-client`, used by the shell
  and Pirita.
- Toolkit additions, each with its own tests: fullscreen request for an app window; an overlay layer
  surface hosted by an app process.
- No blocking IO on the UI thread; every child process bounded in time and output; every download
  bounded in size.
- New dependency: `yaml-rust2`, approved by the author on 2026-12-20, used only by the import.
- One landing for the whole program (author's rule), with the shared changes it needs.

## Left to the builder

Names of internal types and modules; the exact Spanish names of winetricks verbs beyond the ones in
the preview; the watcher's polling interval within 1–3 s; the layout of the components page within the
approved runners page's shape.
