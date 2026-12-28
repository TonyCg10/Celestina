# Pirita: native Linux programs (PIR-12)

Request (author, 2026-12-28): Pirita must launch native Linux programs and `.sh` scripts, not only Windows ones. Scope: files the person picks (no installed apps, no `.desktop`).

Preview, variant A, approved by the author on 2026-12-28: `/home/toni/CODIGO/previews/2026-12-28-pirita-nativos/index.html`.

## Approaches

| Approach | Trade-off |
|---|---|
| A. A loose program flagged native, no prefix, no runner (chosen) | reuses library, covers, play time, console, watcher; Wine-only actions must be hidden |
| B. A separate `Linux` section and type | easier to find; second path through every view (rejected in preview, variant B) |
| C. A `.sh` run inside a bottle | keeps one model; a Linux program has no use for a prefix |

## Decisions

- Kind: ELF, `.sh`, `.AppImage`, any other non-`.exe`/`.msi` file that is ELF or starts with `#!`. Anything else is refused at add time.
- Home: always `"Sueltos"`; tiles carry a `Linux` badge; page header says `"Programa de Linux"`.
- Settings shown: executable, arguments, gamescope, MangoHud, gamemode, discrete GPU, isolation (network and folders when on). Nothing else. Working directory is the file's folder.
- Isolation off by default. When on, the program's private home is `<program folder>/home`, the file's folder is writable.
- No execute permission: card `"El archivo no tiene permiso de ejecución"` with `"Dar permiso y jugar"`; permissions change only on that button. A `.sh` with `+x` and no `#!` runs with `bash`.
- PS freeze: Melibea does not see these as games today (it knows `SteamAppId` and `WINESERVERSOCKET`). Melibea also accepts a process with `PIRITA_RUN` in its environment. Separate repository, its own commit.

## Non-goals

Installed applications, `.desktop` files, installers (`.run` is just a program), Steam Linux Runtime, environments for native programs, frame limit for native.
