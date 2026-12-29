# PIR-14 — scripts before and after a game (plan and design)

Request (author, 2026-12-28): scripts before launch and similar, as Bottles has. Preview, variant A, approved on 2026-12-28: `/home/toni/CODIGO/previews/2026-12-28-pirita-scripts/index.html`. The author also said: approve what you do, go on until it lands.

One delivery, one landing, unit PIR-14, ledger `docs/plans/active/2026-11-25-cel-tracks-docs.md`. PIR-13 must be on `main` first: rebase onto it before editing code.

## Decisions

- Two settings per program and environment, inherited as the rest: before playing, after closing. A file the person picks in the window. No arguments, no import from Bottles.
- Windows and native programs.
- Scripts run outside the sandbox, with the host environment plus `PIRITA_PROGRAM` (name) and `PIRITA_FOLDER` (the program's folder); cwd is the script's folder; a `.sh` without `+x` or shebang runs with `bash`. They never carry `PIRITA_RUN`.
- Before: wait at most 60 s. Non-zero exit, spawn error or timeout: the game does not start; card `"No se abrió el juego: el script de antes falló"` with `"Jugar sin el script"` (that launch only). A timeout kills the script's process group; a success leaves what it started running.
- After: runs when the game has ended, also after `"Cerrar"`; a failure only leaves a notice.
- Security: with isolation on, a script the game could write (inside the prefix, the program's folder or a writable shared folder, after resolving links) is refused with its own card text, `"El juego podría cambiar este script; muévelo fuera de sus carpetas"`. Otherwise an isolated game could run code outside the sandbox. Check at launch, and again for the after script before it runs.

## Chunks

| Chunk | What | Model, effort | Why |
|---|---|---|---|
| PIR-14.1 | core, io and watcher | Sonnet 5.6, medium | runs code outside the sandbox |
| PIR-14.2 | window | Sonnet 5.6, medium | approved screens |
| PIR-14.R | final review | Opus 5.6, high | sandbox escape surface |

## PIR-14.1

- `pirita-core/src/settings.rs`: `pre_script`, `post_script: Option<PathBuf>`, as `Setting` in `ProgramSettings`; old files unchanged.
- `pirita-io/src/script.rs`: run with timeout and process group; `writable_by_game(script, places) -> bool`.
- `pirita/run`: before script ahead of preparing the launch, "Cancelar" still works while it runs; new `state::Failure` variants; after script once the game ends.
- Tests: inheritance; success, failure, timeout; no `PIRITA_RUN` in its environment; refusal through a symlink; after script runs on close.

## PIR-14.2

- Card `"SCRIPTS · CORREN FUERA DEL AISLAMIENTO"` on the program page and the environment page, rows `"Antes de jugar"` and `"Al cerrar"`, buttons `"Elegir archivo"` and `"Quitar"`, as the preview.
- Failure card and the one-launch `"Jugar sin el script"`, also reachable from console mode's failure text.
- Tests: rows, reset to the environment's value, `check_fit` for both pages.

## Closing

`cargo fmt`, `python3 scripts/session-checks.py pirita`, `/simplify`, evidence linked in the ledger row, final review and fixes, validation rows from the next free id. No smoke, no nest. Then land from the canonical checkout, only when it is on `main` with no other landing running: `python3 scripts/land-unit.py unit/pirita/PIR-14 --kind maintenance --summary "Add scripts before and after a game to Pirita"`. After landing: remove the worktree and branch after checking they match `main`.
