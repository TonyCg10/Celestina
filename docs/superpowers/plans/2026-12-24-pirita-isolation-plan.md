# Pirita Isolation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan chunk by chunk. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** every Wine process Pirita starts runs inside `bwrap` and sees only the system read-only, its runner, its prefix, its executable's folder and the folders the person chose; with `"Aislar el programa"`, `"Red"` and `"Carpetas que ve"` inherited from the bottle and shown as the approved `"AISLAMIENTO"` block.

**Architecture:** the pure argument builder and folder rules live in `celestina-rs/crates/pirita-core/src/sandbox/`; `pirita/src/io/sandbox.rs` runs every Wine call through it, owns the shared Wine server folder and the D-Bus proxy; the window adds the block and the folders dialog.

**Tech Stack:** Rust, `pirita-core`, `pirita` (on `celestina-app`), host `bwrap` 0.13 and `xdg-dbus-proxy`. No new crate.

**Spec:** [`docs/superpowers/specs/2026-12-24-pirita-isolation-design.md`](../specs/2026-12-24-pirita-isolation-design.md). Look: `/home/toni/CODIGO/previews/2026-12-24-pirita-aislamiento/index.html` (9A and 10A–10C, approved 2026-12-24).

## Global Constraints

- Same rules as PIR-1's plan, "Global Constraints" ([`2026-12-20-pirita-plan.md`](2026-12-20-pirita-plan.md)): one worktree `sh scripts/worktree.sh open suite PIR-2`, chunks checked only with `cargo check` and filtered tests, the battery (`cargo fmt`, `python3 scripts/session-checks.py pirita`) once at the end, `/simplify`, one review, no smoke, no nest, never running `pirita`, `wine`, `bwrap` or a game against the real session or the author's files, subagent briefing rules.
- Ledger: TRK-1 row `PIR-2`, prefix `suite:`, evidence `docs/evidence/2026-12-DD-pir-2.md`. The author lands: `python3 scripts/land-unit.py unit/suite/PIR-2 --kind milestone --summary "..."` (Pirita is registered now, so a milestone bump is allowed; fall back to `maintenance` only if the guard refuses, and say why).
- `celestina-app` is at about 19,997 of 20,000 lines: PIR-2 does not touch it. Anything a view needs from the toolkit that is missing goes in `pirita/src`.
- No unisolated fallback anywhere: a sandbox that cannot start is an error shown to the person.
- Tests never run `bwrap`: `wrap` is tested on its argument list; the runner is tested with a fake `bwrap` script in a temporary `PATH`, as PIR-1's IO tests do.
- Copy in `pirita/src/copy.rs`, exactly the spec's "Screens" strings.

## Review Focus

- A chosen folder that is `/`, `$HOME`, a parent of `$HOME`, `~/.ssh`, a symlink to one of them, or Pirita's data folder: refused with its reason, never bound (`check_folder_refuses_home_and_its_parents`, `check_folder_follows_symlinks`).
- Two programs of one bottle started one after the other: both sandboxes bind the same `/tmp/.wine-<uid>`, so one `wineserver` serves the prefix (`every_sandbox_shares_the_wine_server_folder`).
- `bwrap` missing or failing at start: the watcher reports it and starts nothing (`missing_bwrap_starts_nothing`, `bwrap_start_failure_is_reported`).
- A PIR-1 manifest without the new keys: loads, gets isolation on and folders from Bottles' override or the executables' folders, and is saved once (`old_manifest_migrates_once`).
- The game's environment inside: only the plan's variables, `PIRITA_RUN` included, no `DBUS_SESSION_BUS_ADDRESS` without gamemode (`env_is_cleared_and_set`, `no_bus_without_gamemode`).

## Deliveries → chunks

| Delivery | Chunks | Landings |
|---|---|---|
| PIR-2 · Aislamiento | 1 settings, migration rule and folder rules; 2 `bwrap` arguments; 3 sandbox runner at every Wine call site; 4 import and first-load migration; 5 window block and folders dialog; 6 docs and validation | 1 |

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| Session PIR-2 | Opus 5.5 | medium | security boundary across core, IO and the watcher |
| 1 settings, rules | Sonnet 5.5 (subagent) | medium | pure types and tests |
| 2 `bwrap` arguments | Opus (session) | high | the boundary itself; order of mounts matters |
| 3 runner, call sites | Opus (session) | high | wineserver sharing, D-Bus proxy lifetime, six call sites |
| 4 import, migration | Sonnet 5.5 (subagent) | medium | keyfile parsing and a one-time rewrite |
| 5 window | Sonnet 5.5 (subagent) | medium | views on the existing page pattern |
| 6 docs | Sonnet (session) | medium | text |
| `.R` review | Sonnet 5.5 for 2 and 3; Opus 5.5 for 1, 4, 5 | high | other model than the implementer |

---

## Delivery PIR-2

### Chunk 1: settings, migration rule and folder rules

**Files:** `celestina-rs/crates/pirita-core/src/settings.rs`, new `pirita-core/src/sandbox/{mod.rs,folders.rs}` + `tests/sandbox.rs`; `store.rs` if the migration needs a flag.

**Interfaces (produced):**
- `BaseSettings { …, isolate: bool /* serde default true */, network: bool /* default true */, folders: Vec<Folder> }`; `Folder { path: PathBuf, writable: bool }`.
- `ProgramSettings { …, isolate: Setting<bool>, network: Setting<bool>, folders: Vec<Folder> }`; `resolve` unions folders, the program's mode winning for the same path.
- `fn check_folder(path: &Path, home: &Path, pirita_data: &Path) -> Result<PathBuf, FolderRefusal>` (canonicalises; `FolderRefusal::{NotAbsolute, Root, Home, ParentOfHome, Secret(&'static str), PiritaData, Missing}`).
- `fn migrated_folders(bottles_override: Option<&str>, exe_dirs: &[PathBuf]) -> Vec<Folder>`: from the keyfile's `filesystems=` (absolute, existing, `:ro` → read-only; `!`, `xdg-`, `~`, `/run/` skipped), else the executables' folders, deduplicated.

- [ ] Tests: `isolation_defaults_on`, `program_folders_add_to_bottle`, `program_mode_wins_for_same_path`, `check_folder_refuses_home_and_its_parents` (`/`, `/home`, `$HOME`), `check_folder_refuses_secrets` (`~/.ssh/x`, `~/.gnupg`, `~/.local/share/keyrings`), `check_folder_follows_symlinks` (a link to `$HOME` refused), `migrated_folders_reads_the_override` (the author's line from the spec → three read-write folders, `/run/udev` and `!~/Games/umu` skipped), `migrated_folders_falls_back_to_exe_dirs`.
- [ ] `cargo test -p pirita-core --manifest-path celestina-rs/Cargo.toml sandbox` and `settings`.
- [ ] Commit `suite-milestone: Add Pirita's isolation settings and folder rules`.

### Chunk 2: the `bwrap` arguments

**Files:** `pirita-core/src/sandbox/{bwrap.rs}` + tests.

**Interfaces (produced):**
- `SandboxSpec { home: PathBuf, uid: u32, runtime_dir: PathBuf, runner: PathBuf, components: PathBuf, prefix: PathBuf, exe_dir: Option<PathBuf>, folders: Vec<Folder>, network: bool, wine_server_dir: PathBuf, display: Display { wayland: Option<PathBuf>, x11: Option<PathBuf>, pipewire: Option<PathBuf>, pulse: Option<PathBuf> }, devices: Vec<PathBuf>, bus: Option<PathBuf>, extra_ro: Vec<PathBuf>, env: Vec<(String, String)>, host_links: Vec<(PathBuf, PathBuf)> }`.
- `fn wrap(bwrap: &Path, spec: &SandboxSpec, inner: &[OsString]) -> Vec<OsString>`: the spec's list in this order: unshare flags, `--new-session`, system ro binds and `host_links` (`/bin`, `/lib`, `/lib64`, `/sbin` as `--symlink`), `--proc`, `--dev`, devices, `--tmpfs /tmp`, `--tmpfs <home>`, `--tmpfs <runtime_dir>` with `--perms 0700` before it, then display sockets, `wine_server_dir` → `/tmp/.wine-<uid>`, runner and components ro, prefix rw, exe folder rw, folders, `extra_ro`, bus socket → `<runtime_dir>/bus`, `--clearenv`, `--setenv` pairs, `--chdir`, `--`, `inner`. Binds under `<home>` come after its tmpfs.

- [ ] Tests on exact slices: `unshare_net_only_without_network`, `tmpfs_home_precedes_binds_under_it`, `every_sandbox_shares_the_wine_server_folder` (`--bind <runtime>/pirita/wine /tmp/.wine-1000`), `readonly_folder_uses_ro_bind`, `env_is_cleared_and_set` (`--clearenv` then `--setenv PIRITA_RUN <token>`), `no_bus_without_gamemode` (no `DBUS_SESSION_BUS_ADDRESS`, no bus bind), `bus_socket_bound_and_pointed_at`, `missing_display_socket_is_left_out`, `inner_follows_double_dash`.
- [ ] `cargo test -p pirita-core --manifest-path celestina-rs/Cargo.toml bwrap`.
- [ ] Commit `suite-milestone: Build the bwrap command for a Pirita program`.

### Chunk 3: the runner at every Wine call site

**Files:** new `pirita/src/io/sandbox.rs` + tests; `pirita/src/run/mod.rs` (game spawn, launch order `gamescope -- bwrap -- gamemoderun mangohud wine`), `run/close.rs` (`wineserver -k` inside a sandbox with the same binds), `io/prefix.rs` (new-prefix steps), `io/wine.rs` (`reg_import`), `io/winetricks.rs` (`run`; its cache `~/.cache/winetricks` replaced by a bound `<pirita data>/cache/winetricks`), `app/add.rs` and `app/mod.rs` (installer run), `io/tools.rs` (`bwrap`, `xdg-dbus-proxy`).

**Interfaces (produced):**
- `fn spec_for(dirs: &Dirs, effective: &Effective, ctx: &SandboxCtx) -> Result<SandboxSpec, SandboxError>` (devices listed at call time from `/dev/dri`, `/dev/ntsync`, `/dev/input/event*`, `/dev/hidraw*`; display sockets from the environment; folders through `check_folder`, a refused one dropped with a warning).
- `fn command(spec: &SandboxSpec, inner: &[OsString], tools: &HostTools) -> Result<Command, SandboxError>` (`SandboxError::MissingBwrap` when isolation is on and `bwrap` is absent).
- `struct BusProxy` started by the watcher only with gamemode: `xdg-dbus-proxy <addr> <runtime>/pirita/bus-<token> --filter --talk=com.feralinteractive.GameMode`, waits up to 2 s for the socket, killed and its socket removed on drop.
- `<runtime>/pirita/wine` created 0700 once.
- With `"Aislar el programa"` off: the same call sites run unwrapped, and the watcher logs `pirita: <id> runs without isolation`.

- [ ] Tests with a fake `bwrap` and fake `xdg-dbus-proxy` in a temporary `PATH` that record their argv: `game_runs_inside_bwrap`, `gamescope_wraps_bwrap`, `close_kills_wineserver_inside_the_sandbox`, `prefix_steps_run_inside`, `winetricks_runs_inside_with_its_cache`, `missing_bwrap_starts_nothing`, `bwrap_start_failure_is_reported`, `proxy_only_with_gamemode`, `proxy_socket_removed_on_drop`, `isolation_off_runs_unwrapped_and_logs`.
- [ ] `cargo test --manifest-path pirita/Cargo.toml io::sandbox` and `run::`.
- [ ] Commit `suite-milestone: Start every Pirita program inside bwrap`.

### Chunk 4: import and first-load migration

**Files:** `pirita/src/app/import.rs`, `pirita/src/app/state.rs` (load path), `pirita-core/src/import/mod.rs` if the imported bottle carries the folders.

- Import: read `~/.local/share/flatpak/overrides/com.usebottles.bottles` (64 KiB cap; missing is fine) and set each imported bottle's `folders` with `migrated_folders`; mark the bottle so the sub-line says `"· traídas de los permisos de Bottles"` (`folders_from_bottles: bool`).
- Load: a manifest whose TOML lacks `isolate` gets the defaults and `migrated_folders(override, its programs' exe folders)`, then one atomic save.

- [ ] Tests: `import_takes_folders_from_the_override`, `import_without_override_uses_exe_folders`, `old_manifest_migrates_once` (second load writes nothing), `override_over_cap_ignored`.
- [ ] `cargo test --manifest-path pirita/Cargo.toml app::`.
- [ ] Commit `suite-milestone: Give imported and existing bottles their isolation folders`.

### Chunk 5: window block and folders dialog

**Files:** `pirita/src/app/program.rs`, `bottle.rs`, new `app/folders.rs`, `copy.rs`, `tests.rs`.

As preview 9A, 10A, 10B, 10C: the `"AISLAMIENTO"` block (shield, globe, folder icons from `celestina-style`), inheritance rows with `"Propio"` and reset as the other rows; with isolation off the row is amber and the fixed warning plate with `"Volver a aislarlo"` shows below the block; `"Cambiar"` opens the folders dialog (bottle's folders listed without remove, the program's own with mode select and `"Quitar carpeta"`, `"Añadir carpeta"` through the portal folder chooser, `check_folder` refusals shown under the list, `"Cancelar"` / `"Guardar"`). Amber is the warning colour the PIR-1 downgrade plate already uses.

- [ ] Tests: `isolation_rows_show_inheritance`, `isolation_off_shows_warning`, `back_to_isolated_clears_own`, `folders_dialog_lists_bottle_then_own`, `refused_folder_is_named`, `bottle_folders_say_from_bottles`.
- [ ] `cargo test --manifest-path pirita/Cargo.toml app::`.
- [ ] Commit `suite-milestone: Show Pirita's isolation block and folders dialog`.

### Chunk 6: docs and validation

**Files:** `pirita/{README.md,STATUS.md,VALIDATION.md}`, evidence.

VALIDATION (author only): VAL-PIR-10 a game of each bottle starts isolated and plays, with sound and gamepad; VAL-PIR-11 from inside a game's file dialog, `Z:\home\toni` shows nothing of the real home; VAL-PIR-12 `"Red"` off: a launcher reports no connection; VAL-PIR-13 pause, Guide and `"Cerrar el juego"` still work isolated; VAL-PIR-14 a winetricks dependency installs isolated. VAL-PIR-8 (uninstall Bottles) now waits for VAL-PIR-10–14.

- [ ] `bash scripts/check-architecture-contract.sh`.
- [ ] Commit `suite-milestone: Document Pirita's isolation and its validation`.

### Close of the delivery

- [ ] `cargo fmt`; `python3 scripts/session-checks.py pirita` (run count in the evidence).
- [ ] `/simplify`; `stop-slop` on the docs.
- [ ] `PIR-2.R` with `/code-review`, models per the table; 2 rounds at most (3 if a finding is a hole in the boundary).
- [ ] Evidence: models, rounds, defects, runs; "no smoke ran; no sandbox was started against the real session".
- [ ] Ask the author to land.
