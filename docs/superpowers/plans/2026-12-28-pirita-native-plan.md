# PIR-12 — native Linux programs (plan)

Spec: `docs/superpowers/specs/2026-12-28-pirita-native-design.md` (read it and its preview). One delivery, one Celestina landing, unit PIR-12, ledger `docs/plans/active/2026-11-25-cel-tracks-docs.md`, validation from VAL-PIR-46. Worktree already open: `/home/toni/CODIGO/CELESTINA.worktrees/pirita-PIR-12` (branch `unit/pirita/PIR-12`).

## Chunks

| Chunk | What | Model, effort | Why |
|---|---|---|---|
| PIR-12.1 | core and io | Sonnet 5.6, medium | model and sandbox seam |
| PIR-12.2 | watcher | Sonnet 5.6, medium | branch in an existing flow |
| PIR-12.3 | window | Sonnet 5.6, medium | approved screens |
| PIR-12.4 | Melibea detection | Sonnet 5.6, medium | a few lines, other repository |
| PIR-12.R | final review | Opus 5.6, high | touches the sandbox |

## PIR-12.1 core and io

- `pirita-core/src/program.rs`: `Program.native: bool`, `#[serde(default)]`; schema stays 1. A native program is `Home::Loose`, its `BottleFile` has `loose = true`, `bottle.base.isolate = false`.
- New `pirita-core/src/launch/native.rs`: `pub fn plan_native(base, program, ctx) -> LaunchPlan`. argv = `wrap::wrappers(..)` + (`bash` when the file has no `#!` and is not ELF) + exe + split args. Env = host env, then the person's variables, discrete-GPU variables as `rules()` sets them, `MANGOHUD=1` when on, `PIRITA_RUN` last. `APPIMAGE_EXTRACT_AND_RUN=1` when isolated. No DLLs, registry, proton sync or frame limit. cwd = `program.working_dir()`. The file's first bytes reach the planner as an argument (core does no IO).
- `pirita-io`: `pub fn file_kind(path) -> Result<FileKind, _>` (`Elf`, `Shebang`, `Script` for `.sh` without `#!`, `Windows`, `Unknown`), bounded read; `is_executable(path)`; `make_executable(path)` (adds `u+x` only). Creating a native program makes `loose/<slug>/` with `home/` and the manifest, no prefix; removes the folder on failure.
- `pirita-io/src/sandbox`: `Place` accepts no runner; native uses `home/` as the writable private directory and the exe folder as the exe directory. A native sandbox binds nothing else new.
- `watch/output.rs` `FirstWindow::first`: for a native launch any new xwayland-satellite window counts (today only Wine app ids), otherwise `Abriendo…` never closes for X11 programs.
- Tests: kinds (ELF, shebang, `.sh` without shebang, text file, `.exe`); argv and env of `plan_native`; old manifest without `native` loads; isolated native never mounts the person's home; X11 window detection for native.

## PIR-12.2 watcher (`pirita/run`)

- `run/mod.rs`: native branch before runner detection: no runner, prefix, registry import or `wine::version`. Same marker, `centre::run`, liveness and play-time ledger.
- `close`: a native close signals the token's processes only; no `wineserver -k` (make the wineserver optional in `CloseCtx`).
- Not executable: new `state::Failure` variant, set before spawning.
- Control centre detail line: `"Programa de Linux"`.
- Tests: liveness ends when the native process exits; close without wineserver; failure for a file without `+x`.

## PIR-12.3 window (`pirita/src`)

- Chooser filter `add_filter()`: offer `"Programas"` (`*.exe *.msi *.sh *.AppImage`, both cases) and `"Todos los archivos"`; same for `Cambiar ejecutable`. If the portal helper takes one filter only, extend it.
- Add modal, native file: title, path, the row `"Programa de Linux · script"` / `"· AppImage"` / `"· ejecutable"` with `"Se lanza directamente, sin runner de Windows"`, `"Cancelar"` and `"Añadir"`. No installer switch, no `"DÓNDE"`. Unknown file: notice `"Ese archivo no es un programa"`.
- `Cambiar ejecutable` keeps the kind: a native program accepts only native files and the reverse.
- Tile badge `Linux` (glyph `terminal`); header `"Programa de Linux · …"`.
- Page: only the rows of the spec. No runner, Wayland, Advanced, tools, dependencies, duplicate-into-bottle or move-to-bottle actions. Audit every `loose` path in the window for prefix assumptions.
- Permission card as preview state 4; its button calls `make_executable` then plays.
- Empty library text (`copy::EMPTY_LEAD`): `"o añade un programa de Windows o de Linux"`.
- Tests: modal and page texts for a native program, hidden rows, `check_fit` for both.
- Crate caps: `python3 scripts/check-crate-size.py`.

## PIR-12.4 Melibea (`/home/toni/CODIGO/MELIBEA`)

Follow its `AGENTS.md`. Where a window becomes a game by `WINESERVERSOCKET`, `PIRITA_RUN` also counts, and it does not pull a Wine prefix. Test beside the existing detection tests, README `Standby for games` updated. Its commit is separate from the Celestina landing; install only as its rules say and report what the author must restart.

## Closing

Celestina: `cargo fmt`, `python3 scripts/session-checks.py pirita`, `/simplify`, evidence `docs/evidence/2026-12-28-pir-12.md`, final review, VAL-PIR-46.. (add a `.sh`, an AppImage, permission card, PS freeze with a native game, isolation on). No smoke, no nest. Stop before landing and give the author the command:
`python3 scripts/land-unit.py unit/pirita/PIR-12 --kind maintenance --summary "Run native Linux programs and shell scripts from Pirita"`
