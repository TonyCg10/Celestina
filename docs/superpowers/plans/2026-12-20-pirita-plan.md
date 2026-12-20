# Pirita Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan chunk by chunk. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Pirita, the suite's centre for Windows games and programs outside Steam (bottles, loose programs, runners, components, winetricks, play time, console mode, the pause control centre, gamepad and Guide), landed once, so the author can uninstall Bottles, ProtonPlus and `~/.local/bin/winetricks`.

**Architecture:** One branch `unit/suite/PIR-1`. Pure domain in a new crate `celestina-rs/crates/pirita-core`; the app package `pirita/` (own workspace, binary `pirita`) holds IO, processes, Wayland, evdev and views on `celestina-app`. The shell's Melibea protocol module moves to a new crate `celestina-rs/crates/melibea-client` with v3 added; the shell and Pirita use it. The toolkit gains a fullscreen request and an overlay layer host.

**Tech Stack:** Rust (toolchain as `calcita/rust-toolchain.toml`), `celestina-app`, `celestina-app-kit`, `celestina-ui`, `celestina-paint`, `celestina-wayland`, `celestina-core` (activation), `celestina-tokens`, `siderita-archive` (`contain::Root::verify_tree`), `serde`/`serde_json`/`toml`, `sha2 =0.11` (Sha512, Sha256), `rustix` (fs, process, inotify), `evdev =0.13.2`, `yaml-rust2` (new, approved 2026-12-20). Host children: `curl`, `tar`, `wine`, `wineserver`, `wineboot`, `gamescope`, `gamemoderun`, `mangohud`, winetricks (`bash`).

**Spec:** [`docs/superpowers/specs/2026-12-20-pirita-design.md`](../specs/2026-12-20-pirita-design.md). Look: `/home/toni/CODIGO/previews/2026-12-20-pirita/index.html` (v3; approved 1A, 2A, 3, 4, 5, 7A, 7C, icon 8B). Bottles research: `/home/toni/.config/Claude/side-session-notes/local_fccb0aba-9601-466a-85c7-2d7e674cd07f/pirita-bottles-launch-mapping.md`. Precedents: [`2026-12-18-calcita-rust-plan.md`](2026-12-18-calcita-rust-plan.md) (new package, registry, production scripts), [`2026-12-18-fluorita-rust-plan.md`](2026-12-18-fluorita-rust-plan.md) (toolkit chunks).

## Global Constraints

- Repo `/home/toni/CODIGO/CELESTINA`. One session, one worktree: `sh scripts/worktree.sh open suite PIR-1`. Never edit the canonical checkout. `python3 scripts/agent-context.py PATH` and `code-map PATH` before an area, then `rg`.
- Ledger: one row in TRK-1 (`docs/plans/active/2026-11-25-cel-tracks-docs.md`), id `PIR-1`, prefix `suite:`, born `active`, evidence `docs/evidence/2026-12-DD-pir-1.md`; columns as the `CAL-RUST-1` row. Subjects `suite-milestone:`. Landing is the author's: `python3 scripts/land-unit.py unit/suite/PIR-1 --kind milestone --summary "..."`; the session never lands or pushes.
- Deliveries (`docs/standards/verification.md`, "Deliveries"): a chunk is a commit checked only with `cargo check` and filtered tests of what it touched. Battery (`cargo fmt`, then `python3 scripts/session-checks.py pirita`, plus `celestina` for the shell and toolkit), `/simplify`, review, landing: once, all chunks done. Any extra landing: ask the author first.
- **No smoke, no nest, no screenshots, nothing in the background** (author, 2026-12-17). Never run `pirita`, `wine`, `winetricks`, `gamescope` or any game against the real session or the author's files. Tests use temporary dirs, fixtures and fakes. No release build. Evidence says no smoke ran and lists what nobody saw on screen.
- Never read, copy from or write to `~/.var/app/com.usebottles.bottles`, `~/.local/share/Steam`, `/mnt/*` or `~/.local/bin` in a test. Fixtures are hand-written YAML shaped like the author's (keys listed in chunk 5).
- Machine: `CARGO_BUILD_JOBS=3`; at most two sessions compiling; never kill a process found by looking up a parent pid.
- No `unsafe`. No production `unwrap`/`expect`/`panic!`, no `#[allow]`. New source files start with a 1–2 line header; comments say only what the code does not (`docs/standards/architecture.md`, "Comments"). Every dependency justified in a manifest comment.
- New dependencies: `yaml-rust2` only (approved). `evdev`, `sha2`, `toml` at the versions already in the suite's lockfiles. Nothing else without the author.
- Copy Spanish in `pirita/src/copy.rs` (head `// language-contract: product-copy`), exactly the preview's strings where the preview shows them.
- No token change. Missing values are named constants marked `"token candidate"`: cover 149×224, row tile 176/248, console title 88, control strip 292 high and 64 from the edges, list thumb 26×36.
- Blocking IO never on the UI thread: `celestina-app-kit::worker`. Every child process: timeout and output cap (`curl` 30 min and the asset size + 1 MiB, `tar` 10 min, `wine --version` 5 s, `wineboot` 120 s, winetricks verb 30 min). Every file read from outside bounded.
- Writes: temp file in the same folder then rename; a copy never removes its source; a failed copy removes its partial destination.
- Root `AGENTS.md` at its budget: add nothing without removing as much.
- Subagent prompts start `"Responde en modo caveman: frases cortas, sin relleno"`; carry the chunk text, files, these constraints and the commands; say not to read `docs/contracts/landing.md`, the ledger or the root `AGENTS.md` whole, never to write plans, never `git stash`; they run only `cargo check` and filtered tests and report what they did not verify. No `effort` on subagents.

## Review Focus

- A `bottle.yml` with an unknown key, a missing `External_Programs`, a program whose `path` does not exist, or 3 MiB of YAML: import refuses or degrades per bottle, never panics, never writes a partial bottle (`import_rejects_oversized_yaml`, `import_keeps_unknown_keys_unmapped`, `import_missing_executable_marks_program_broken`).
- A runner switch on a shared prefix to an older wine: warning before anything runs; "make loose" copies first and the bottle's prefix is untouched (`older_runner_warns`, `make_loose_copies_prefix_before_switch`).
- A game that launches through a launcher which exits, then the real game: play time keeps counting and the watcher stays (`launcher_exit_keeps_session`); a frozen game for two hours adds no play time (`frozen_time_not_counted`).
- A download whose checksum does not match, or an archive with `../` or an escaping symlink: nothing lands in `runners/`, staging removed (`checksum_mismatch_installs_nothing`, `escaping_archive_rejected`).
- Two games running and Guide pressed: exactly one process answers; the paused one resumes with its own window id (`guide_lock_single_owner`, `guide_resumes_last_paused`).

## Deliveries → chunks

| Delivery | Chunks | Landings |
|---|---|---|
| PIR-1 · Pirita complete | 1 registry and scaffold; 2 `melibea-client` with v3; 3 toolkit fullscreen and overlay host; 4 model and settings; 5 Bottles import; 6 launch plan; 7 catalogue and inventory; 8 IO adapters; 9 watcher; 10 gamepad; 11 window: library, program, bottle, add program; 12 window: runners, components, import, first start; 13 console mode; 14 control centre; 15 docs and validation | 1 |

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| Session PIR-1 | Opus 5.5 | medium | many crates, processes, a shell change |
| 1 registry, scaffold | Sonnet 5.5 (subagent) | medium | Calcita pattern |
| 2 melibea-client | Opus (session) | medium | moves a shell module; protocol compatibility |
| 3 toolkit | Opus (session) | high | window role and layer role in the host |
| 4 model | Sonnet 5.5 (subagent) | medium | pure types and tests |
| 5 import | Sonnet 5.5 (subagent) | high | hostile YAML, many keys |
| 6 launch plan | Opus (session) | high | the table below; wrong env breaks games silently |
| 7 catalogue | Sonnet 5.5 (subagent) | medium | parsing and counting |
| 8 IO adapters | Opus (session) | high | children, copies, extraction safety |
| 9 watcher | Opus (session) | high | liveness, cgroups, Melibea, close ordering |
| 10 gamepad | Sonnet 5.5 (subagent) | high | evdev, hot-plug, repeat |
| 11, 12 window | Sonnet 5.5 (subagent) | medium | views over `celestina-app` |
| 13 console, 14 control centre | Sonnet 5.5 (subagent) | high | focus, motion, two input sources |
| 15 docs | Sonnet (session) | medium | text |
| `.R` review | Sonnet 5.5 for 2, 3, 6, 8, 9; Opus 5.5 for the rest | high | a model other than the implementer; `/code-review` |

Raise reasoning before model. Evidence records model, reasoning, rounds and defects per chunk.

## Launch mapping

Pirita reproduces Bottles (main `fa1f6e02`, read for data only) for a runner used as plain wine. `<p>` = prefix, `<r>` = runner's dist dir (`<runner>/files` or `<runner>/dist` for a Proton tree, `<runner>` for Wine).

| Setting | Effect |
|---|---|
| runner | `wine` = `<r>/bin/wine64` if present, else `<r>/bin/wine`. Proton tree (has `toolmanifest.vdf` naming proton): before each run copy `libvkd3d-1.dll`, `libvkd3d-shader-1.dll`, `libvkd3d-utils-1.dll` from `<r>/share/default_pfx/drive_c/windows/{system32,syswow64}` (skip if same size and mtime); symlink `<r>/share/{fonts,wine/fonts}/*.tt[fc]` into `drive_c/windows/Fonts`; symlink `<r>/lib/wine/icu/{x86_64,i386}-windows/*.dll` into `system32`/`syswow64` |
| base env | Inherit only: DBUS_SESSION_BUS_ADDRESS, DISPLAY, HOME, LANG, LC_ALL, LC_CTYPE, LC_MESSAGES, MANGOHUD_CONFIG, PATH, PULSE_SERVER, TERM, TZ, USER, WAYLAND_DISPLAY, XAUTHORITY, XDG_CONFIG_HOME, XDG_RUNTIME_DIR, XMODIFIERS, XCURSOR_SIZE. Set `WINEPREFIX=<p>`, `WINEARCH=win64`, `WINE=<wine>`, `WINEDEBUG=fixme-all`, `PIRITA_RUN=<token>`, `LD_LIBRARY_PATH` += runner `lib`, `lib64`, `lib/wine/x86_64-unix`, `lib/wine/i386-unix` that exist |
| env vars | bottle then program (program wins by key); then the rules below add only names not already set |
| DLL overrides | `WINEDLLOVERRIDES` = program's, bottle's (`<dll>=<value>`), `winemenubuilder=`, joined by `;` |
| dxvk on | Install: copy `d3d8,d3d9,d3d10core,d3d11,dxgi` `.dll` from component `x64` → `system32`, `x32` → `syswow64`, old file kept as `<dll>.bck`; registry `HKCU\Software\Wine\DllOverrides` `<dll>=native,builtin`. Env: `WINE_LARGE_ADDRESS_AWARE=1`, `DXVK_SHADER_CACHE_PATH=<bottle>/cache/dxvk_shader`, `STAGING_SHARED_MEMORY=1`, `__GL_SHADER_DISK_CACHE=1`, `__GL_SHADER_DISK_CACHE_PATH=<bottle>/cache/gl_shader`, `MESA_SHADER_CACHE_DIR=<bottle>/cache/mesa_shader` |
| dxvk off in a program, on in the bottle | add `d3d8,d3d9,d3d10core,d3d11,dxgi=b` |
| vkd3d on | Install `d3d12`, `d3d12core` from `x64`/`x86` the same way. Env `VKD3D_SHADER_CACHE_PATH=<bottle>/cache/vkd3d_shader`. Program off: `d3d12,d3d12core=b` |
| dxvk_nvapi on | Install `nvapi64` (x64), `nvapi` (x32); env `DXVK_NVAPIHACK=0`, `DXVK_ENABLE_NVAPI=1`. Program off: `nvapi,nvapi64=b`. (No NVIDIA on this machine: offered, off by default) |
| latencyflex on | Install `latencyflex_layer.dll`, `latencyflex_wine.dll` (from `wine/usr/lib/wine/x86_64-windows`) into `system32`; env `LFX=1`, `VK_ADD_LAYER_PATH` += `<lfx>/layer/usr/share/vulkan/implicit_layer.d`, `LD_LIBRARY_PATH` += `<lfx>/layer/usr/lib/x86_64-linux-gnu`. Off: `DISABLE_LFX=1` |
| fsr, sharpening | only with gamescope: `-F fsr --fsr-sharpness <n>` |
| frame_rate_limit N>0 | `DXVK_CONFIG` += `dxgi.maxFrameRate = N; d3d9.maxFrameRate = N`; `VKD3D_FRAME_RATE=N` |
| discrete_gpu | AMD/Intel: `DRI_PRIME=1`; NVIDIA: `__NV_PRIME_RENDER_OFFLOAD=1`, `__GLX_VENDOR_LIBRARY_NAME=nvidia`, `__VK_LAYER_NV_optimus=NVIDIA_only` |
| sync | `esync`: `WINEESYNC=1`; `fsync`: `WINEFSYNC=1`, `PROTON_NO_NTSYNC=1`; `ntsync` or `wine`: `WINENTSYNC=1` when `/dev/ntsync` is readable and the runner's `wineserver` contains the bytes `ntsync`; `ntsync` unavailable → `fsync` rule |
| wayland | Registry `HKCU\Software\Wine\Drivers` `Graphics=x11,wayland` (deleted when off). With `WAYLAND_DISPLAY` set: `WINE_USE_EGL=1`, remove `DISPLAY`; Proton tree also: overrides `winex11.drv=d;winewayland.drv=b`, `WINE_DISABLE_FULLSCREEN_HACK=1`, `WINE_MOVE_HACK=1`, `PROTON_USE_XALIA=0`, `PROTON_NO_STEAMINPUT=1` |
| gamemode | wrap `gamemoderun` |
| mangohud | without gamescope: wrap `mangohud`, env `MANGOHUD=1`, `MANGOHUD_DLSYM=1`; with gamescope: add `--mangoapp` to gamescope instead (Pirita's choice: no helper script). `mangohud_display_on_game_start` false: `MANGOHUD_CONFIG=read_cfg,no_display` |
| gamescope | wrap `gamescope -w W -h H -W W2 -H H2 -r FPS -o FPS2 [-S integer] [-b] [<custom options split by shell words>] [-f] --`; each numeric only when > 0 |
| virtual_desktop | registry `HKCU\Software\Wine\Explorer` `Desktop=Default`, `...\Explorer\Desktops` `Default=<WxH>`; run `wine explorer /desktop=<program-id>,<WxH> <exe> <args>` |
| run | `wine start /wait /unix <exe> <args>` with cwd = working dir (default the exe's folder); `.msi` → `wine msiexec /i`; `.bat` → `wine cmd /c`; `.lnk` → `wine start /unix` |
| order | `gamescope … --` → `gamemoderun` → `mangohud` → wine command |
| registry | changed registry settings are written with `wine reg import <file>` before the run, only when they differ from `pirita.toml`'s `applied_registry` record |
| unmapped (read-only, no effect) | `custom_dpi`, `renderer`, `decorated`, `mouse_warp`, `take_focus`, `fullscreen_capture`, `pulseaudio_latency`, `hdr`, `lsfg_vk*`, `vkbasalt`, `obsvkc`, `vmtouch*`, `d7vk`, `dpi_scaling`, `hidraw_devices`, `use_*runtime`, `sandbox`, `winebridge`, `versioning*`, `eagle_tracing`, `fixme_logs` (imported as values; the registry state they made is already in the copied prefix) |
| new prefix | `wineboot -i` with `WINEDLLOVERRIDES=winemenubuilder=d;mscoree=d`; wait for `system.reg`, `user.reg`, `drive_c/windows/system32/kernel32.dll` (120 s); replace the home symlinks under `drive_c/users/<user>/` (Desktop, Documents, Downloads, Music, Pictures, Videos) by empty folders; `wineboot -u` |

---

## Delivery PIR-1

### Chunk 1: registry and scaffold

**Files:** `docs/projects.toml` (new `[[projects]]` "Pirita" as Calcita's, `path = "pirita"`, `commit_prefix = "pirita"`, `source_roots = ["pirita/src", "celestina-rs/crates/pirita-core"]`, component scope `pirita-core`; production inputs as Calcita's plus `celestina-rs/crates/pirita-core`, `celestina-rs/crates/melibea-client`, `celestina-rs/crates/siderita-archive`; `artifact_paths = ["celestina/target/release/pirita"]`); `pirita/{Cargo.toml,Cargo.lock,rust-toolchain.toml,AGENTS.md,README.md,STATUS.md,ROADMAP.md,VALIDATION.md,org.celestina.Pirita.desktop}`; `pirita/scripts/{build,verify,deploy,complete,status}-production.sh` from Calcita's with names changed; `pirita/src/{main.rs,lib.rs,copy.rs}`; `celestina-rs/crates/pirita-core/{Cargo.toml,src/lib.rs}` and the workspace member; `celestina-style/icons/apps/org.celestina.Pirita.svg` (= `/home/toni/CODIGO/previews/2026-12-20-pirita/icon-B.svg`, with a header comment as Calcita's: "Pirita is named for pyrite, fool's gold. The glyph is a gold gamepad on the suite's shared tile."); ledger row.

**Interfaces (produced):** `pirita` binary parses `--consola`, `--run <program-id>`, `--exit-after`, `--metrics` (`celestina-app-kit::args`); `pirita_core` crate compiles empty; `copy.rs` holds `APP_NAME = "Pirita"`.

- [ ] Write `args_parse_console_and_run` in `pirita/src/lib.rs` tests: `["--consola"]` → `Mode::Console`; `["--run","<uuid>"]` → `Mode::Run(id)`; none → `Mode::Window`; `--run` without id → error.
- [ ] Run `cargo test --manifest-path pirita/Cargo.toml args_parse` → FAIL; implement `enum Mode { Window, Console, Run(ProgramId) }`, `fn parse(args) -> Result<Mode, ArgsError>`; PASS.
- [ ] `bash scripts/check-architecture-contract.sh` passes; `cargo check --manifest-path pirita/Cargo.toml`.
- [ ] Commit `suite-milestone: Register Pirita and scaffold its package`.

### Chunk 2: `melibea-client` with protocol v3

**Files:** create `celestina-rs/crates/melibea-client/{Cargo.toml,src/lib.rs,src/v3.rs,src/tests.rs}`; move `celestina-rs/crates/celestina-shell/src/melibea.rs` into `melibea-client/src/lib.rs` (keep its module doc and tests; `MAX_TEXT_UNITS` becomes a constant of the new crate with the same value); `celestina-shell/src/lib.rs`: `pub use melibea_client as melibea;` so every `celestina_shell::melibea::…` path in `celestina/src` compiles unchanged; registry: component scope `melibea-client`.

**Interfaces (produced):** `melibea_client::PROTOCOL_VERSION_V3: u32 = 3`; `SUPPORTED_PROTOCOL_VERSIONS = &[1, 2, 3]`; `Message::Suspended { revision: u64, windows: Vec<SuspendedWindow> }`, `SuspendedWindow { id: u64, app_id: String, title: String }`; `Request::{Suspend, Resume, ToggleSuspend}{ window_id: Option<u64> }`, `Request::ListSuspended`; `ActionResult` gains `reason: Option<String>` (serde default, skipped when `None`); `BlockedReason::parse(&str) -> (code: BlockedCode, description)` with codes `not_a_game, game_not_running, protected_process, game_escaped, invalid_rules, systemd, ledger, compositor, Other(String)`; `fn encode(request, version) -> String` (one line).

- [ ] Tests: `v3_suspended_message_parses` (the PROTOCOL-V3 example `{"version":3,"message":{"type":"suspended","revision":1,"windows":[{"id":608,"app_id":"steam_app_1","title":"Game"}]}}`); `v3_toggle_encodes` → `{"version":3,"request":{"type":"toggle_suspend","window_id":null}}`; `v1_result_without_reason_is_byte_identical`; `blocked_reason_splits_code` (`"systemd: …"` → `Systemd`); every moved shell test still passes.
- [ ] `cargo test -p melibea-client --manifest-path celestina-rs/Cargo.toml`; `cargo check --manifest-path celestina/Cargo.toml` (shell compiles through the re-export).
- [ ] Commit `suite-milestone: Move the Melibea protocol into its own crate and add version 3`.

### Chunk 3: toolkit — fullscreen and overlay host

**Files:** `celestina/crates/celestina-wayland/src/window.rs`, `runtime.rs` (`SurfaceCtl::set_fullscreen(bool)` on a window role, no-op on others); `celestina/crates/celestina-app/src/{app.rs,host.rs}` (`AppCx::set_fullscreen(bool)`, `ViewCx::fullscreen() -> bool`); new `celestina/crates/celestina-app/src/overlay.rs` + `overlay/tests.rs`; gallery `examples/gallery.rs`: a "fullscreen" button and an "overlay" button.

**Interfaces (produced):**
- `celestina_app::run_overlay<A: App>(spec: OverlaySpec, app: A) -> Result<(), RunError>`: the same `App` contract on one layer surface. `OverlaySpec { namespace: &'static str, layer: Layer::Overlay, anchors: all four, keyboard: KeyboardInteractivity::Exclusive, exclusive_zone: -1 }`. The app shows and hides it through `AppCx::set_overlay_visible(bool)` (hidden = surface unmapped, loop keeps running and keeps receiving the app's messages through its `Sender`).
- Modal, focus and notice layers behave as on a window; popups are not supported on the overlay (documented).

- [ ] Tests (host-free parts): `overlay_spec_defaults` (anchors, exclusive keyboard, zone −1); `hidden_overlay_keeps_messages` (a message sent while hidden reaches `App::message`); `fullscreen_state_follows_configure` (a configure with the fullscreen state sets `ViewCx::fullscreen`).
- [ ] `cargo test -p celestina-app --manifest-path celestina/Cargo.toml overlay`, `… fullscreen`; `cargo check -p celestina-wayland`.
- [ ] Commit `suite-milestone: Let an application go fullscreen and host an overlay surface`.

### Chunk 4: model, settings and persistence (`pirita-core`)

**Files:** `celestina-rs/crates/pirita-core/src/{ids.rs,settings.rs,bottle.rs,program.rs,store.rs,runner.rs,version.rs}` + `tests/` per module.

**Interfaces (produced):**
- `ProgramId(Uuid-as-String)`, `BottleSlug(String)` (ASCII `[a-z0-9-]`, from the name).
- `enum Setting<T> { Inherit, Own(T) }`; `struct ProgramSettings` and `struct BaseSettings` with the fields of the spec's Settings list (runner: `RunnerId`; `wayland: bool`; `dxvk: Option<Version>`; `vkd3d: Option<Version>`; `nvapi: bool`; `latencyflex: bool`; `fsr: bool`; `fsr_sharpness: u8` (0–20); `frame_rate_limit: u16`; `discrete_gpu: bool`; `sync: Sync {Wine, Esync, Fsync, Ntsync}`; `gamemode`, `mangohud`, `mangohud_on_start: bool`; `gamescope: Gamescope {on, game: (u16,u16), window: (u16,u16), fps: u16, fps_unfocused: u16, integer_scaling, borderless, fullscreen: bool, extra: String}`; `virtual_desktop: Option<(u16,u16)>`; `env: BTreeMap<String,String>`; `dll_overrides: BTreeMap<String,String>`; `unmapped: BTreeMap<String,String>`).
- `fn resolve(base: &BaseSettings, own: &ProgramSettings) -> Effective` (maps merge by key, program wins).
- `struct Bottle { slug, name, base: BaseSettings, windows: String, dependencies: Vec<Dependency{name, source: Bottles|Winetricks}>, last_wine: Option<WineVersion>, applied_registry: BTreeMap<String,String> }`; `struct Program { id, name, exe: PathBuf, cwd: Option<PathBuf>, args: String, cover: Option<PathBuf>, secondary: Vec<Secondary{name, exe}>, home: Home::{Bottle(BottleSlug), Loose}, settings: ProgramSettings }`; a loose program stores `BaseSettings` too.
- `store::load(path) -> Result<BottleFile, StoreError>`, `store::save(path, &BottleFile)`: TOML `schema = 1`, unknown keys kept (`toml::Table` remainder), size cap 1 MiB, temp + rename.
- `WineVersion::parse("wine-10.0-20260425 (CachyOS)") -> (10, 0, …)`; `fn downgrade(prefix_last: &WineVersion, chosen: &WineVersion) -> bool` (major.minor compare).

- [ ] Tests: `program_inherits_runner`, `program_own_runner_wins`, `env_merges_program_wins_by_key`, `toml_round_trip_keeps_unknown_keys`, `store_refuses_over_1_mib`, `older_runner_warns` (`11.0` prefix, `10.0` chosen → true; `11.0`→`11.0` false), `slug_from_name` (`"Juegos-DW"` → `juegos-dw`).
- [ ] `cargo test -p pirita-core --manifest-path celestina-rs/Cargo.toml`.
- [ ] Commit `suite-milestone: Add Pirita's bottles, programs and inherited settings`.

### Chunk 5: Bottles import (`pirita-core::import`)

**Files:** `pirita-core/src/import/{mod.rs,bottle_yml.rs,library_yml.rs,launchers.rs}`, `pirita-core/tests/fixtures/bottles/{Juegos/bottle.yml,library.yml}` (hand-written, author's key shapes, fake paths under `/games/`); `Cargo.toml`: `yaml-rust2` with the comment "Reads Bottles' bottle.yml and library.yml once, at import; nothing writes YAML."

**Interfaces (produced):** `fn read_bottle(yaml: &str, dir: &Path) -> Result<ImportedBottle, ImportError>`; `ImportedBottle { bottle: Bottle, programs: Vec<Program>, runner_name: String, dxvk: Option<String>, vkd3d: Option<String>, covers: Vec<(ProgramId, PathBuf)>, warnings: Vec<ImportWarning> }`; `fn read_library(yaml, root) -> Vec<(ProgramId, PathBuf)>` (`thumbnail: grid:<file>` → `<bottle>/grids/<file>`); `fn group_launchers(&mut Vec<Program>)`.

Mapping: `Parameters.*` → `BaseSettings` per the Launch mapping table's keys; `Runner`, `DXVK`, `VKD3D`, `Windows`, `Environment_Variables`, `DLL_Overrides`, `Installed_Dependencies` (source Bottles); `External_Programs.<id>` → `Program` (`name`, `path`, `folder`, `arguments` only if `arguments_enabled`, each non-null of `dxvk, vkd3d, dxvk_nvapi, gamescope, gamemode, fsr, latencyflex, discrete_gpu, sync, virtual_desktop` → `Own`, `environment` → env, `removed: true` skipped). Launchers: a program whose name ends in ` Launcher` and whose folder equals another program's folder, or named `bootstrapper-v2`, becomes `secondary` of that program.

- [ ] Tests: `juegos_fixture_maps_runner_and_components` (`Proton-CachyOS Latest`, `dxvk-3.1.1`, `vkd3d-proton-3.1`), `program_nulls_inherit`, `program_false_dxvk_is_own_off`, `arguments_ignored_when_disabled`, `launcher_grouped_under_game` (Victoria 3 + Victoria 3 Launcher → one program, one secondary), `import_keeps_unknown_keys_unmapped` (`lsfg_vk` → `unmapped`), `import_rejects_oversized_yaml` (> 2 MiB → error), `import_missing_executable_marks_program_broken`, `library_maps_thumbnail_to_grid_file`.
- [ ] `cargo test -p pirita-core --manifest-path celestina-rs/Cargo.toml import`.
- [ ] Commit `suite-milestone: Read Bottles bottles into Pirita's model`.

### Chunk 6: launch plan (`pirita-core::launch`)

**Files:** `pirita-core/src/launch/{mod.rs,env.rs,dlls.rs,registry.rs,wrap.rs,sync.rs}` + tests.

**Interfaces (produced):** `fn plan(e: &Effective, p: &Program, ctx: &LaunchCtx) -> LaunchPlan`; `LaunchCtx { prefix, bottle_dir, runner: RunnerLayout{dist, is_proton, wine, wineserver}, host_env: Vec<(String,String)>, wayland_display: bool, ntsync: bool, gpu: Gpu{Amd,Intel,Nvidia}, token, tools: HostTools{gamescope, gamemoderun, mangohud: Option<PathBuf>} }`; `LaunchPlan { argv: Vec<OsString>, env: Vec<(String,String)>, cwd: PathBuf, dll_installs: Vec<DllInstall{from, to, backup}>, proton_sync: Vec<FileSync>, registry: Vec<RegEdit>, warnings }`; `fn new_prefix_steps(runner) -> Vec<Step>` (the table's "new prefix" row).

- [ ] Tests, one per table row, asserting exact strings: `base_env_whitelist_only`, `dxvk_env_and_installs`, `program_dxvk_off_adds_builtin_override`, `frame_limit_sets_dxvk_config_and_vkd3d`, `sync_ntsync_falls_back_to_fsync`, `wayland_proton_overrides`, `gamescope_args_order` (game 1920×1080, window 3840×2160, fps 120, unfocused 10, borderless, extra `"--force-grab-cursor"`, fullscreen → `["gamescope","-w","1920","-h","1080","-W","3840","-H","2160","-r","120","-o","10","-b","--force-grab-cursor","-f","--", …]`), `mangohud_under_gamescope_uses_mangoapp`, `wrapper_order`, `virtual_desktop_runs_explorer`, `msi_uses_msiexec`, `user_env_wins_over_defaults`, `token_always_set`.
- [ ] `cargo test -p pirita-core --manifest-path celestina-rs/Cargo.toml launch`.
- [ ] Commit `suite-milestone: Build Pirita's launch command as Bottles does`.

### Chunk 7: catalogue and inventory (`pirita-core::catalogue`)

**Files:** `pirita-core/src/catalogue/{mod.rs,defaults.rs,release.rs,inventory.rs}` + tests and JSON fixtures of one GitHub release per source.

**Interfaces (produced):** `struct Source { name, kind: Kind{Runner(Family), Dxvk, Vkd3d, Nvapi, LatencyFlex, Winetricks}, forge: Forge{Github, Gitlab}, repo, asset: Glob, checksum: Option<Glob>, checksum_kind: Sha512|Sha256 }`; defaults: Proton-CachyOS (`CachyOS/proton-cachyos`, `proton-cachyos-*-x86_64.tar.xz`, `*.sha512sum`), GE-Proton (`GloriousEggroll/proton-ge-custom`, `GE-Proton*.tar.gz`, `*.sha512sum`), DXVK (`doitsujin/dxvk`, `dxvk-*.tar.gz`, none), VKD3D-Proton (`HansKristian-Work/vkd3d-proton`, `vkd3d-proton-*.tar.zst`, none), dxvk-nvapi (`jp7677/dxvk-nvapi`, `dxvk-nvapi-*.tar.gz`, none), LatencyFleX (`ishitatsuyuki/LatencyFleX`, `latencyflex-*.tar.xz`, none), winetricks (`Winetricks/winetricks`, source tarball tag, none). The session verifies each repo's real asset names with `curl -s https://api.github.com/repos/<repo>/releases?per_page=1` before writing the defaults, and records them in the evidence. `fn merge(defaults, user_toml) -> Vec<Source>`; `fn parse_releases(json, &Source) -> Vec<Release{tag, asset_url, size, checksum_url}>` (cap 4 MiB JSON, 50 releases); `fn usage(&[Program], &[Bottle]) -> BTreeMap<RunnerId, usize>`; `fn unused(...) -> Vec<RunnerId>` excluding read-only sources; `fn update_offer(installed, releases) -> Option<Offer{from, to, programs}>`; `fn detect(roots: &Roots) -> Vec<Runner>` over Pirita's `runners/` (source `Pirita` or `Bottles` per a `source` file written at copy), `~/.local/share/Steam/compatibilitytools.d`, `~/.var/app/com.valvesoftware.Steam/.local/share/Steam/compatibilitytools.d`, `/usr/share/steam/compatibilitytools.d` (source `Steam`, read-only) and `wine` on PATH (source `System`, read-only); a folder without `files/bin/wine`, `dist/bin/wine` or `bin/wine` is skipped.

- [ ] Tests: `detect_marks_steam_read_only`, `detect_skips_folder_without_wine`, `user_catalogue_overrides_by_name`, `ge_release_picks_tarball_and_sha512`, `oversized_json_rejected`, `usage_counts_inherited_programs`, `steam_runner_never_unused`, `update_offer_lists_affected_programs`.
- [ ] `cargo test -p pirita-core --manifest-path celestina-rs/Cargo.toml catalogue`.
- [ ] Commit `suite-milestone: Add Pirita's catalogue of runner and component sources`.

### Chunk 8: IO adapters (`pirita/src/io/`)

**Files:** `pirita/src/io/{copy.rs,tools.rs,download.rs,extract.rs,wine.rs,winetricks.rs,prefix.rs,paths.rs}` + tests.

**Interfaces (produced):**
- `paths::Dirs::from_env() -> Dirs` (the spec's Storage table).
- `copy::reflink_tree(src, dst, exclude: &[&str]) -> Result<CopyReport, CopyError>`: `rustix::fs::ioctl_ficlone` per file (fall back error `NotReflinkable` on `EXDEV`/`EOPNOTSUPP`), dirs and symlinks recreated, never follows a link out of `src`; `copy::real_tree` with progress and a cancel flag; both write into `<dst>.partial` and rename at the end; failure removes `<dst>.partial`. `copy::tree_size(src) -> u64`, `free_space(dir) -> u64` (`statvfs`).
- `tools::check() -> HostTools` (`which` over PATH for `cabextract unzip 7z curl tar wine gamescope gamemoderun mangohud bash`).
- `download::fetch(url, dest, max_bytes, progress, cancel) -> Result<PathBuf, DownloadError>` through `curl --fail --location --silent --show-error --max-filesize <n> --output <dest.part>`; `download::verify(path, expected_hex, kind)`.
- `extract::untar(archive, staging, verify: contain::Root) -> Result<PathBuf, ExtractError>`: `tar -x --no-same-owner -f archive -C staging`, then `Root::verify_tree`; any failure removes staging; returns the single top folder.
- `wine::version(wine) -> Result<WineVersion>` (5 s, cached by path+mtime); `wine::reg_import(plan, file)`; `prefix::create(runner, dir)` runs `new_prefix_steps`; `prefix::apply_installs(&LaunchPlan)` (DLL copies with `.bck`, Proton sync).
- `winetricks::install(dirs) -> Result<WinetricksVersion>` (download tag tarball, extract `src/winetricks`, chmod 0755); `winetricks::verbs(script) -> Vec<Verb{name, title, category}>` (from `winetricks list-all` output, 60 s); `winetricks::run(verb, prefix, wine, progress)`.

- [ ] Tests (temp dirs, fake executables written by the test into a temp PATH): `reflink_falls_back_with_named_error_on_tmpfs`, `failed_copy_removes_partial`, `copy_never_follows_escaping_link`, `checksum_mismatch_installs_nothing`, `escaping_archive_rejected` (a tar built in the test with `../x`), `fetch_respects_max_bytes` (fake `curl` that writes more), `wine_version_times_out`, `winetricks_list_parses_categories`, `tools_check_reports_missing`.
- [ ] `cargo test --manifest-path pirita/Cargo.toml io::`.
- [ ] Commit `suite-milestone: Add Pirita's copies, downloads, extraction and wine helpers`.

### Chunk 9: the watcher (`pirita --run`)

**Files:** `pirita/src/run/{mod.rs,liveness.rs,pause.rs,session.rs,close.rs,guide.rs,melibea.rs}` + tests.

**Interfaces (produced):**
- `run::main(id) -> ExitCode`: load, resolve, `prefix::apply_installs`, `reg_import` if needed, spawn the plan (`setsid` already done by the caller), record `last_wine`, loop.
- `liveness::scan(proc_root: &Path, token) -> Scan{alive: Vec<Pid>, only_wineserver: bool, frozen: bool}`: reads `<proc>/<pid>/environ` (4 KiB cap, 4096 pids), `<proc>/<pid>/cgroup`, and `/sys/fs/cgroup/<path>/cgroup.events` (`frozen 1` under an `app-melibea-game-` scope). End after two consecutive scans with nothing but `wineserver`.
- `session::Ledger::append(path, Session{program, start, end, paused_secs})` (one TSV line ≤ 256 bytes, `O_APPEND`); `session::totals(path) -> BTreeMap<ProgramId, Totals{total, today, last}>` (cap 16 MiB, skips bad lines).
- `pause::Tracker`: feeds `(Scan.frozen, Message::Suspended)`; yields `Paused{window_id: Option<u64>}` / `Running`; the window id = the entry added to the list in the same revision the cgroup froze; `paused_secs` grows only while frozen.
- `melibea::Client::connect() -> Result<Client>` on Melibea's socket (path and framing as the shell provider `celestina/src/providers/melibea.rs`), v3 `subscribe`, `send(Request) -> ActionResult` with 2 s timeout; reconnect every 1 s.
- `close::close(client, window_id, pids, prefix, others_using_prefix)`: `resume` → `SIGTERM` → 10 s → `SIGKILL` → `wineserver -k` (with `WINEPREFIX`) only when `others_using_prefix` is false.
- `guide::Lock::acquire(runtime_dir) -> Lock` (`flock` on `$XDG_RUNTIME_DIR/pirita/guide.lock`, waiting thread); `guide::on_press(state) -> Request` (`Resume{last paused id}` else `ToggleSuspend{None}`).

- [ ] Tests with a fake `/proc` tree and fake cgroup files: `launcher_exit_keeps_session`, `wineserver_alone_ends_session_after_two_scans`, `frozen_time_not_counted`, `pause_attributes_new_list_entry`, `pause_without_attribution_still_counts`, `close_resumes_before_kill`, `close_spares_shared_wineserver`, `guide_lock_single_owner`, `guide_resumes_last_paused`, `ledger_skips_corrupt_line`, `ledger_line_bounded`.
- [ ] `cargo test --manifest-path pirita/Cargo.toml run::`.
- [ ] Commit `suite-milestone: Add Pirita's game watcher with play time and pause`.

### Chunk 10: gamepad (`pirita/src/pad/`)

**Files:** `pirita/src/pad/{mod.rs,devices.rs,map.rs}` + tests; manifest: `evdev = "=0.13.2"` with the comment "Reads gamepads without grabbing them: navigation and the Guide button."

**Interfaces (produced):** `pad::spawn(sender: Sender<PadEvent>) -> PadHandle` (thread; scans `/dev/input/event*` for devices with `BTN_SOUTH` or `BTN_MODE`; `inotify` on `/dev/input` for hot-plug; never grabs); `enum PadEvent { Nav(Dir), Accept, Back, Menu, Guide }`; `map::Repeat` (first repeat 400 ms, then every 80 ms; stick dead zone 40 % of the axis range).

- [ ] Tests on `map` with synthetic `InputEvent`s: `dpad_maps_to_nav`, `stick_dead_zone`, `held_direction_repeats_400_then_80`, `btn_mode_is_guide`, `release_stops_repeat`.
- [ ] `cargo test --manifest-path pirita/Cargo.toml pad::`.
- [ ] Commit `suite-milestone: Read gamepads for Pirita's navigation and Guide`.

### Chunk 11: window — library, program, bottle, add program

**Files:** `pirita/src/app/{mod.rs,nav.rs,library.rs,program.rs,bottle.rs,deps.rs,add.rs,state.rs}` + tests; `copy.rs`.

Screens as preview 1A, 2A, 3 (sizes in Global Constraints and the spec's Screens). Side list: `"Biblioteca"`, `"BOTELLAS"` with each bottle and count, `"Sueltos"`, `"Runners"`, `"Componentes"`. Top bar: search field, `"Añadir programa"`, the gamepad button (label `"Modo consola"`). Program page rows say `"Como la botella"` or show `"Propio"` + `rotate-ccw` (`"Volver a como la botella"`); the runner selector runs `downgrade` and shows the warning plate with `"Cancelar"` / `"Hacerlo suelto"`. `"Jugar"` spawns `pirita --run <id>` with `setsid`. Add program: portal file chooser (`celestina-app-kit::portal`), choose bottle or loose; loose → `prefix::create`; installer → run, then list new `.lnk` under `drive_c/ProgramData/Microsoft/Windows/Start Menu` and `drive_c/users/*/AppData/Roaming/Microsoft/Windows/Start Menu` (target read from the `.lnk`'s LinkInfo local path, bounded 64 KiB) and propose them. Dependencies modal (`deps.rs`): winetricks verbs from `winetricks::verbs`, Spanish titles for `vcrun2022` `"Visual C++ 2015–2022"`, `dotnet48` `".NET Framework 4.8"`, `d3dx9` `"DirectX 9 (d3dx9)"`, `d3dcompiler_47`, `xact` `"XAudio y XACT"`, `corefonts` `"Fuentes básicas de Windows"`, `vcrun2010` `"Visual C++ 2010"`, `d3dx11_43` `"DirectX 11 (d3dx11)"`; others show the verb and winetricks' own title. A Bottles-recorded name equal to or mapped to a verb (`d3dx9`→`d3dx9`, `vcredist2010`→`vcrun2010`, `d3dx11`→`d3dx11_43`, `arial32`→`corefonts` partial) shows `"Ya instalada"`.

- [ ] Tests: `bottles_names_count_as_installed`, `library_states_from_sessions_and_scan` (paused/running badges), `program_rows_show_inheritance`, `reset_to_inherit_clears_own`, `make_loose_from_warning_copies_then_switches`, `new_lnk_listed_after_installer`, `lnk_target_parse_bounded`.
- [ ] `cargo test --manifest-path pirita/Cargo.toml app::`.
- [ ] Commit `suite-milestone: Add Pirita's library, program and bottle pages`.

### Chunk 12: window — runners, components, import, first start

**Files:** `pirita/src/app/{runners.rs,components.rs,import.rs,first_start.rs}` + tests; `copy.rs`.

Screens as preview 4 and 5. Import: finds `~/.var/app/com.usebottles.bottles/data/bottles` then `~/.local/share/bottles`; per bottle `copy::reflink_tree` (exclude `bottle.yml*`, `grids`, `icons`, `cache`); on `NotReflinkable` show size, free space, `"Copiar"` (real copy, cancellable). Covers and icons go to `art/<program-id>.<ext>`; the bottle's runner and DXVK/VKD3D folders are reflink-copied into `runners/` and `components/` with a `source` file `Bottles`. Runners: `"Copiar prefijos y pasar"` copies affected prefixes to `copias/` before switching; delete only when `usage == 0` and the source is not read-only.

- [ ] Tests: `import_skips_existing_slug`, `import_non_btrfs_asks_before_copy`, `update_copies_prefixes_before_switch`, `delete_refused_when_used`, `first_start_opens_import_when_bottles_found`.
- [ ] `cargo test --manifest-path pirita/Cargo.toml app::`.
- [ ] Commit `suite-milestone: Add Pirita's runners, components and Bottles import`.

### Chunk 13: console mode

**Files:** `pirita/src/console/{mod.rs,view.rs,nav.rs}` + tests.

Preview 7A at the output's size: tabs `"Juegos"`, `"Recientes"`, `"Botellas"`; clock; `"Gestionar"` (back to the window); row of tiles 176 (focused 248, outline 4 white, offset 6); background = focused cover scaled to cover, blur and the two gradients; primary action `"Jugar"` / `"Seguir"` / `"Ir al juego"` by state, secondary `"Opciones"` / `"Cerrar el juego"`; three cards `"TIEMPO JUGADO"`, `"ÚLTIMA VEZ"`, `"BOTELLA"`; key hints. Enter: `AppCx::set_fullscreen(true)`. Input: keyboard and `PadEvent`. Motion: tile size 250 ms, background crossfade 350 ms, both off under reduced motion. Single instance: a second `pirita --consola` raises the existing window in console mode.

- [ ] Tests: `nav_right_stops_at_end`, `primary_action_by_state`, `guide_in_console_without_game_does_nothing`, `reduced_motion_no_crossfade`.
- [ ] `cargo test --manifest-path pirita/Cargo.toml console::`.
- [ ] Commit `suite-milestone: Add Pirita's console mode`.

### Chunk 14: control centre (in the watcher)

**Files:** `pirita/src/run/centre.rs` + tests; `copy.rs`.

`run_overlay` from chunk 3, namespace `pirita-centre`. Shown while `pause::Tracker` says paused. Preview 7C: strip 292 high, 64 from the bottom and sides, radius 48; cards: game (cover 112×168, `"EN PAUSA"`, name, bottle and runner, `"Seguir"`), `"TIEMPO"` (today and total), `"Cerrar el juego"`, `"Ir a Pirita"`; hints `"Mover"`, `"Elegir"`, `"Seguir jugando"`. Focus starts on `"Seguir"`. Enter/A activates; Esc/B = `"Seguir"`. `"Cerrar el juego"` opens a modal `"¿Cerrar <nombre>? Lo que no hayas guardado se pierde."` with `"Cancelar"` / `"Cerrar el juego"` (danger). `"Ir a Pirita"` starts `pirita --consola` through activation. Entrance 350 ms standard curve, exit 150 ms to 0.9; reduced motion: fade.

- [ ] Tests: `centre_focus_starts_on_resume`, `escape_resumes`, `close_asks_first`, `resume_hides_on_list_change`.
- [ ] `cargo test --manifest-path pirita/Cargo.toml centre`.
- [ ] Commit `suite-milestone: Add Pirita's control centre over a paused game`.

### Chunk 15: docs and validation

**Files:** `pirita/{README.md,STATUS.md,ROADMAP.md,VALIDATION.md}`; `docs/evidence/2026-12-DD-pir-1.md`; registry checks.

VALIDATION (author only): VAL-PIR-1 import the three bottles and play one game of each; VAL-PIR-2 a program with its own runner in `Juegos`; VAL-PIR-3 pause by bind and by Guide, control centre, resume, play time without the pause; VAL-PIR-4 `"Cerrar el juego"`; VAL-PIR-5 download a runner and pass programs to it; VAL-PIR-6 install a dependency with winetricks; VAL-PIR-7 console mode with the gamepad; VAL-PIR-8 uninstall Bottles, ProtonPlus and `~/.local/bin/winetricks`, then VAL-PIR-1 again. README documents the niri bind the author may add: `Mod+G { spawn "pirita" "--consola"; }` (his config, not this repo).

- [ ] `bash scripts/check-architecture-contract.sh`.
- [ ] Commit `suite-milestone: Document Pirita and its validation`.

### Close of the delivery

- [ ] `cargo fmt`; `python3 scripts/session-checks.py pirita` and `python3 scripts/session-checks.py celestina` (run count in the evidence).
- [ ] `/simplify` in the session; `stop-slop` on the docs.
- [ ] `PIR-1.R` final review with `/code-review`, models per the table; 2 rounds at most.
- [ ] Evidence: models, rounds, defects, runs; "no smoke ran; nobody has seen the window, console mode or control centre on screen".
- [ ] Ask the author to land.

## Outside this repository

- Melibea and the niri fork: no change.
- Author's niri config (optional): the console-mode bind in chunk 15.
