# Magnetita in Rust Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan chunk by chunk. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Magnetita (the phone link's desktop client) written in Rust on `celestina-app`, in the approved look, landed once with what the base lacks; then, on the author's word, made the installed `magnetita` with the Qt client removed.

**Architecture:** One branch `unit/suite/MAG-RUST-1` holds the base work (lifts, drop target, second window, video picture, QR control) and the app (`magnetita/rust/`, binary `magnetita-rust`) over a new crate `magnetita-client` that the Qt build also uses until the switch. `MAG-RUST-2` switches and removes Qt.

**Tech Stack:** Rust (toolchain `celestina/rust-toolchain.toml`), `celestina-app`, `celestina-app-kit`, `celestina-wayland`, `celestina-paint`, new `celestina-video` (`libmpv2 =6.0.0`), `magnetita-core`, `celestina-core` (URI codec), `zbus` 5, `qrcode 0.14.1`.

**Spec:** [`docs/superpowers/specs/2026-12-16-magnetita-rust-design.md`](../specs/2026-12-16-magnetita-rust-design.md). Look: <https://claude.ai/artifact/Ltn5kyzs4uLgC1RAe9DfZv> (variant A, mirror M1). Precedent: [`2026-12-14-selenita-rust-plan.md`](2026-12-14-selenita-rust-plan.md) (its three-delivery split no longer applies).

## Global Constraints

- Repo `/home/toni/CODIGO/CELESTINA`. One session, one worktree: `scripts/worktree.sh open suite MAG-RUST-1`; never edit the canonical checkout. `python3 scripts/agent-context.py PATH` and `code-map PATH` before an area, then `rg`.
- Ledger: one row in TRK-1 (`docs/plans/active/2026-11-25-cel-tracks-docs.md`), id `MAG-RUST-1`, prefix `suite:`, born `active`, evidence `docs/evidence/2026-12-DD-mag-rust-1.md`; columns as the `SEL-RUST-2` row. Subjects `suite-maintenance:`. Landing is the author's: `python3 scripts/land-unit.py unit/suite/MAG-RUST-1 --kind maintenance`; the session never lands or pushes.
- Deliveries (`docs/standards/verification.md`): a chunk is a commit checked only with `cargo check -p <crate>` (or `--manifest-path`) and filtered tests. Battery, smoke, nest screenshots, `/simplify`, review, landing: once, all chunks done. Any extra landing: ask the author first.
- Machine: `CARGO_BUILD_JOBS=3`; at most two sessions compiling; one smoke at a time; measure and hand over only with load < 8. Never kill a process found by looking up a parent pid.
- Never run `celestina`, `magnetita`, `magnetita-rust` or any app (even `--help`) against the real session or the real daemon. Nests only via `scripts/nest-run.sh` / `celestina/scripts/dev-session.sh --own-bus`, always `MAGNETITA_FAKE=1`.
- `unsafe`: only the three blocks of chunk 4, in `celestina/crates/celestina-wayland/src/egl.rs`, each stating its invariant. No production `unwrap`/`expect`/`panic!`, no `#[allow]`. New source files start with a 1–2 line header; comments say only what the code does not (`docs/standards/architecture.md`, `"Comments"`). Every dependency justified in a manifest comment.
- Copy Spanish in `magnetita/rust/src/copy.rs` (head `language-contract: product-copy`), from the Qt `qsTr()`/QML strings unless the spec changed them. Spanish in docs only as quoted code-span literals.
- No token change: missing values are named constants marked `"token candidate"` (e.g. the 64 px banner, 54 px battery ring, 200 px QR, 420 px chooser).
- Root `AGENTS.md` at its budget: add nothing without removing as much.
- Strangler: Qt stays the installed `magnetita` and the daemon's `--mirror` target until the author validates and says to switch.
- Subagent prompts start `"Responde en modo caveman: frases cortas, sin relleno"`; carry the chunk text, files, these constraints and commands; say not to read `docs/contracts/landing.md`, the ledger or write plans; they run only `cargo check` and filtered tests and report what they did not verify. No `effort` on subagents.

## Review Focus

- Mirror started and stopped 10 times, then closed with the stream live: no leak, no crash, render context dropped before `Mpv` with GL current (`celestina-video` test `dropping_the_player_frees_the_render_context_first`; nest run, RSS logged).
- A drop mixing local files, an `https://` URI and a non-UTF-8 path while a send is in flight: local files sent byte-exact, the rest counted in the notice, `"Hay un envío en curso"` for the second drop (`a_drop_while_sending_is_refused`, `non_local_uris_are_counted_not_sent`).
- The daemon gone and back mid-session: `"Servicio no disponible"` then the cards again, with no stale snapshot applied after a newer one (`a_stale_snapshot_is_dropped`, `service_loss_and_return`).
- `--mirror` with no main window: Escape or the compositor's close ends the process; a second `--mirror` while one runs does not open two mirrors (`mirror_only_quits_with_the_mirror`).
- Cuprita, Hematita, Selenita after the lifts: same tests by count, smoke phases unchanged.

## Deliveries → chunks

| Delivery | Chunks | Landings |
|---|---|---|
| MAG-RUST-1 · base + app ready for validation | 1 lifts; 2 drop target; 3 second window; 4 video picture; 5 `magnetita-client`; 6 package, window, fake, guards, smoke; 7 Dispositivos + QR; 8 Mensajes + Ajustes; 9 send chooser; 10 mirror window; 11 validation rows | 1 |
| MAG-RUST-2 · switch and Qt removal (author's word) | 12 switch; 13 removal | 1 |

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| Session MAG-RUST-1 | Opus 5.5 | medium | toolkit, `unsafe`, video lifetimes |
| 1 lifts | Sonnet 5.5 (subagent) | medium | mechanical, tests as checklist |
| 2 drop target | Opus (session) | medium | protocol lifetimes, reader thread |
| 3 second window | Opus (session) | medium | host with two toplevels |
| 4 video picture | Opus (session) | high | GL `unsafe`, mpv ownership |
| 5 `magnetita-client` | Sonnet 5.5 (subagent) | high | moving code under the Qt build |
| 6 package | Sonnet 5.5 (subagent) | medium | Selenita pattern |
| 7, 8, 9 pages | Sonnet 5.5 (subagent) | medium | views over the client |
| 10 mirror | Opus (session) | medium | video + raw input + mirror-only |
| 11 docs | Sonnet (session) | medium | text |
| `.R` review | Sonnet 5.5 for chunks 2, 3, 4, 10; Opus 5.5 for the rest | high | a model other than the implementer; `/code-review` |
| Session MAG-RUST-2 | Sonnet 5.5 | medium | moves and removals |

Raise reasoning before model. Evidence records model, reasoning, rounds and defects per chunk.

---

## Delivery MAG-RUST-1

### Chunk 1: lifts

**Files:** `celestina/crates/celestina-app-kit/src/topbar.rs` (absorb what `selenita/src/app.rs` `fn top_bar` adds); `celestina/crates/celestina-app/src/worker.rs` (the body `cuprita/src/worker.rs` and `hematita/src/worker.rs` share; Cuprita's `Gate` stays); `celestina/crates/celestina-app/src/controls/testing.rs` gains `measure`, `laid_out`, `rect_of`, `texts`, `label_in`; the three apps import them and delete their copies.

- [ ] Characterise: test counts of `cuprita`, `hematita`, `selenita` (`cargo test --manifest-path <app>/Cargo.toml`).
- [ ] Move; `cargo check -p celestina-app -p celestina-app-kit`, each app's `cargo check --manifest-path`; counts unchanged. Commit `suite-maintenance: Move the copied top bar, worker and test helpers into the app toolkit`.

### Chunk 2: drop target

**Files:** `celestina-wayland/src/{data_device.rs,dnd.rs,input.rs,runtime.rs}` (port the spike's drop half; read the patch, do not apply it); `celestina-app/src/{app.rs,host.rs}`; gallery `--drop-demo`.

**Interfaces (produced):** `WindowOptions::drop_mime: Option<&'static str>` (only `"text/uri-list"` accepted, ADR 0012); `UiEvent::DropHover { key: Option<Key> }` (node under the pointer, `None` on leave); `UiEvent::Dropped { key: Key, bytes: Vec<u8> }`. Read on thread `celestina-drop`, cap 1 MiB, deadline 2 s; over cap or late = no event, logged.

- [ ] Failing tests: `a_drop_is_offered_only_the_declared_mime`, `an_oversize_drop_is_dropped`, `hover_follows_the_node_and_clears_on_leave`, `dropped_bytes_are_exact` (non-UTF-8 name).
- [ ] Implement; `cargo check -p celestina-wayland -p celestina-app`; filtered tests. Commit `suite-maintenance: Add a drop target to the app toolkit`.

### Chunk 3: second window

**Files:** `celestina-app/src/{app.rs,host.rs}`, `host/tests.rs`.

**Interfaces (produced):** `AppCx::open_window(spec: WindowSpec) -> WindowId`, `AppCx::close_window(WindowId)`, `AppCx::set_window_title(WindowId, &str)`; `App::window_view(&self, id: WindowId, cx: &ViewCx) -> Option<View>` (default `None`); `App::window_input(&mut self, id, ev: RawInput, cx)` with `RawInput::{Pointer { x, y, phase }, Button { button: u32, pressed: bool, x, y }, Wheel { dx, dy, x, y }, Key { keysym: u32, pressed: bool }}` in the window's logical px; `App::window_closed(&mut self, id, cx)`. A window whose spec sets `raw_input: true` gets no focus ring, no controls, no shortcuts. `WindowOptions::start_hidden` plus an open second window = mirror-only.

- [ ] Failing tests: `a_second_window_gets_its_own_view`, `raw_input_reaches_the_app_unmapped`, `closing_the_second_window_reports_it`, `a_hidden_main_with_a_second_window_keeps_running`.
- [ ] Implement; checks; commit `suite-maintenance: Let an app window open a second toplevel with raw input`.

### Chunk 4: video picture

**Files:** `celestina-wayland/src/egl.rs` (`ProcLoader`, `VideoTarget`: the spike's blocks 2, 3, 4); `celestina-paint/src/{painter.rs,backend.rs}`; new `celestina/crates/celestina-video/{Cargo.toml,src/lib.rs,src/player.rs}`; `celestina/Cargo.toml` members; `celestina-app` (`App::video(&mut self, cx: &mut VideoCx)` before images, GL current); `docs/decisions/0015-app-windows-on-the-shell-toolkit.md` point 7 (the report's proposed text, verbatim); `scripts/architecture_scanners.py` if it counts `unsafe`.

**Interfaces (produced):** `Painter::adopt_texture(tex: NonZeroU32, size: (u32, u32)) -> Result<PixmapId, PaintError>` (released with `release_pixmap`); `VideoTarget::{ensure(size) -> Result<bool, EglError>, fbo(), texture(), restore(size), destroy()}`; `celestina_video::Player::new(options: &[(&str, String)], cx: &VideoCx) -> Result<Player, VideoError>` (passes `RenderParam::WaylandDisplay`); `Player::load(path: &Path)`, `Player::frame(&mut self, cx: &mut VideoCx, size: (u32, u32)) -> Option<ImageHandle>` (renders when mpv's update flag is set, else the last image), `Player::events() -> impl Iterator<Item = VideoEvent>` (`Started`, `Ended`, `Failed(String)`); the update callback sets an `AtomicBool` and sends a redraw through the window's `Sender`. `Drop` destroys the render context with GL current, then `Mpv`.

- [ ] Failing tests (pure parts and a nest-free stub): `dropping_the_player_frees_the_render_context_first`, `no_frame_is_drawn_without_an_update`, `the_target_is_resized_only_on_size_change`.
- [ ] Implement; `cargo check -p celestina-wayland -p celestina-paint -p celestina-video -p celestina-app`; gallery `--video-demo FILE` with a control over the picture. Commit `suite-maintenance: Add the video picture to the app toolkit`.

### Chunk 5: `magnetita-client`

**Files:** new `celestina-rs/crates/magnetita-client/{Cargo.toml,src/lib.rs}`; `git mv` from `magnetita/src/`: `devices.rs`, `projection.rs`, `pairing.rs`, `commands.rs`, `mirror_input.rs`, the Qt-free parts of `send.rs`, `messages.rs`, `controller.rs` (snapshot ordering, the `PLUGINS` table), `mirror_view.rs` (`engine_options`, link watcher); `celestina-rs/Cargo.toml`, both lockfiles, `magnetita/Cargo.toml` (path dep), `docs/projects.toml` (magnetita `source_roots`/`commit_roots` gain the crate), `magnetita/AGENTS.md` (boundary names the crate).

- [ ] Characterise on `main`: `cargo test --manifest-path magnetita/Cargo.toml`; counts by module.
- [ ] Move one module at a time, `cargo check -p magnetita-client` and `cargo check --manifest-path magnetita/Cargo.toml` after each; counts unchanged. Commit `suite-maintenance: Move Magnetita's Qt-free client code to the magnetita-client crate`.

### Chunk 6: package, window, fake, guards, smoke

**Files:** `magnetita/rust/{Cargo.toml,Cargo.lock,rust-toolchain.toml}`, `src/{lib.rs,main.rs,app.rs,copy.rs,fake.rs,tests.rs}`; `celestina/scripts/smoke/magnetita.sh` (`# smoke-paths: magnetita/rust/ celestina-rs/crates/magnetita-client/ celestina/crates/celestina-app/ celestina/crates/celestina-video/`); `celestina/scripts/smoke.sh` (phase after `selenita`); `scripts/session-checks.py` (`FAST_CHECKS["magnetita"]` adds `--manifest-path rust/Cargo.toml` until the switch); `scripts/check-lock-alignment.py` (`PAIRS` gains `("celestina/Cargo.lock", "magnetita/rust/Cargo.lock")`); `scripts/activation_contract.py` if it flags the app id.

**Interfaces (produced):** `struct Magnetita: App`; `WindowOptions { size: (980, 800), min_size: (420, 480), drop_mime: Some("text/uri-list"), start_hidden: args.mirror }`; arguments `CommonArgs` + `--send PATH…` + `--mirror`; `Mode::from_env("MAGNETITA_FAKE")`: scripted snapshots (one phone, call ringing, media, three conversations, two paired devices, two commands) and a fake mirror writing `$SMOKE_DIR/mirror.h264` to the FIFO. Section enum for app-kit `nav` with Ctrl+1…3.

- [ ] Prove the layout first: `bash scripts/check-architecture-contract.sh`, `python3 scripts/check-lock-alignment.py`. A refusal that is not mechanical stops the delivery with the alternative for the author.
- [ ] Failing tests: `nav_lists_the_three_sections`, `ctrl_1_to_3_select_sections`, `width_under_720_shows_the_rail`, `fake_mode_is_chosen_by_the_environment_variable`, `a_stale_snapshot_is_dropped`, `every_icon_control_has_a_label`, `a_file_without_send_is_ignored`.
- [ ] Implement the window shell with empty pages; smoke: `magnetita-rust --log-sections --exit-after 30` with the fake, one window `org.celestina.MagnetitaRust`, keys Ctrl+1…3 log the section. Commit `suite-maintenance: Add the Rust window of Magnetita`.

### Chunk 7: Dispositivos and the QR control

**Files:** `magnetita/rust/src/{devices.rs,pairing.rs}`; `celestina-app/src/controls/qr.rs` (`qr(key: Key, modules: &[bool], side: usize, px: f32) -> View`, light plate, dark modules `canvas`); spec §Dispositivos is the checklist.

- [ ] Failing tests: `the_call_banner_offers_only_the_allowed_actions`, `the_key_button_shows_only_for_unpaired`, `mirror_button_reads_detener_while_open`, `the_mirror_menu_has_sound_and_screen_items`, `pairing_counts_down_and_expires`, `the_qr_has_the_modules_given`, `a_drop_while_sending_is_refused`, `non_local_uris_are_counted_not_sent`, `service_loss_and_return`.
- [ ] Implement; `cargo check --manifest-path magnetita/rust/Cargo.toml`, filtered tests. Commit `suite-maintenance: Add Magnetita's devices page`.

### Chunk 8: Mensajes and Ajustes

**Files:** `magnetita/rust/src/{messages.rs,settings.rs}`; spec §Mensajes, §Ajustes.

- [ ] Failing tests: `opening_messages_asks_the_phone_once`, `escape_leaves_the_thread`, `enter_sends_and_clears_the_field`, `unread_rows_are_bold_with_a_pill`, `forget_calls_the_daemon_and_waits_for_the_snapshot`, `a_command_needs_name_and_program`, `a_plugin_row_toggles_on_click`.
- [ ] Implement; checks; commit `suite-maintenance: Add Magnetita's messages and settings pages`.

### Chunk 9: send chooser

**Files:** `magnetita/rust/src/send.rs`; `main.rs`.

- [ ] Failing tests: `one_device_sends_without_a_window`, `several_devices_open_the_chooser`, `the_exit_code_says_whether_the_send_arrived`.
- [ ] Implement (420 px window, spec §Send); checks; commit `suite-maintenance: Add Magnetita's send chooser`.

### Chunk 10: mirror window

**Files:** `magnetita/rust/src/mirror.rs`; uses chunks 3, 4, 5.

- [ ] Failing tests: `buttons_map_to_back_home_recents`, `f1_f2_f3_map_to_back_home_recents`, `drags_are_merged`, `mirror_only_quits_with_the_mirror`, `the_title_starts_with_espejo`.
- [ ] Implement: second window `"Espejo · NAME"`, `Player` with `magnetita_client` `engine_options`, states `"Conectando con NAME…"` / projection failure texts, niri IPC sizing as the Qt build. Checks; commit `suite-maintenance: Add Magnetita's mirror window`.

### Chunk 11: validation rows

**Files:** `magnetita/VALIDATION.md` rows `VAL-MAG-RUST-1` (devices, call, media, pairing on the real phone), `-2` (messages), `-3` (settings), `-4` (send and drop), `-5` (mirror and `--mirror`, 30 min); `magnetita/STATUS.md`.

- [ ] Commit `suite-maintenance: Add the validation rows of Magnetita in Rust`.

### Delivery MAG-RUST-1, once every chunk is done

- [ ] `cargo fmt`; `python3 scripts/session-checks.py celestina`, `... magnetita`, `... cuprita`, `... hematita`, `... selenita` (run 1; more than 2 runs explained).
- [ ] Smoke, one at a time, private build: `--only magnetita`, `--only launcher,appwindow`, `--only cuprita`, `--only hematita`, `--only selenita`.
- [ ] Nest (`MAGNETITA_FAKE=1`), scale 1 and 1.5, beside the preview's boards: `Main`, each panel of `A-estados`, `A-mensajes` both, `A-ajustes`, chooser three states, mirror M1 and `"Conectando"`; mirror 10 start/stop cycles and 30 min with RSS logged; drop demo from Hematita.
- [ ] `/simplify` (session, no subagents); `stop-slop` on docs; review `MAG-RUST-1.R` with `/code-review`, cap 3 rounds (`unsafe`); evidence (unseen: the real phone, real calls, Orca); landing command, critical tier. The author then validates with `magnetita-rust` installed beside the Qt build.

---

## Delivery MAG-RUST-2 (only on the author's word)

### Chunk 12: switch

**Files:** `git mv magnetita/rust/* magnetita/` over the removed Qt files (13 first if paths collide); package and binary `magnetita`, app id `org.celestina.Magnetita`; `magnetita/org.celestina.Magnetita.desktop`; `docs/projects.toml` (`kind` and `toolchains = ["rust"]` as Hematita's Rust entry); `magnetita/scripts/build-production.sh`; `session-checks.py`, `check-lock-alignment.py`, smoke app id.

- [ ] Commit `suite-maintenance: Make the Rust build the installed Magnetita`.

### Chunk 13: Qt removal

**Files:** delete `magnetita/{qml,build.rs}` and the Qt `src/`; drop `cxx`, `cxx-qt*`, `fluorita-qt` deps; rewrite `AGENTS.md`, `README.md`, `STATUS.md`.

- [ ] Commit `suite-maintenance: Remove the Qt build of Magnetita`.
- [ ] `cargo fmt`; `session-checks.py magnetita`; smoke `--only magnetita`; `/simplify`; review `MAG-RUST-2.R` (cap 2); evidence (rollback: last Qt release artifact path); landing command. `VALIDATION.md`: the daemon's `--mirror` launch opens the Rust mirror.

## Self-review (done)

- Spec coverage: each spec section maps to chunks 2–10; lifts to 1; ADR text to 4; one landing plus the switch.
- Interfaces: `WindowId`, `RawInput`, `VideoCx`, `ImageHandle`, `drop_mime` used in 7–10 as defined in 2–4.
