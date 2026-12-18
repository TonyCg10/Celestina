# Fluorita in Rust Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan chunk by chunk. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fluorita (the suite's media library and player) written in Rust on `celestina-app`, in the approved look, landed once with the toolkit pieces Siderita will reuse; then, on the author's word, made the installed `fluorita` with the Qt window removed.

**Architecture:** One branch `unit/suite/FLU-RUST-1` holds the toolkit work (second windows with controls, grid, media cell, stage, chrome, transport, player on a client handle, still formats, offscreen raster, icons) and the app (`fluorita/rust/`, binary `fluorita-rust`) over the unchanged `fluorita-core` and an additive `fluorita-engine`. `FLU-RUST-2` switches and removes the Qt window; `fluorita-qt` stays for Siderita.

**Tech Stack:** Rust (toolchain `celestina/rust-toolchain.toml`), `celestina-ui`, `celestina-paint` (femtovg), `celestina-wayland`, `celestina-app`, `celestina-app-kit`, `celestina-video` (`libmpv2 =6.0.0`), `celestina-image` (`image =0.25.6`), `fluorita-core`, `fluorita-engine`, `celestina-core` (activation, URI codec, trash via `siderita-ops`), `zbus` 5 blocking API (MPRIS, `Fluorita1`), host `/usr/bin/ffmpeg` as a child (ADR 0009).

**Spec:** [`docs/superpowers/specs/2026-12-18-fluorita-rust-design.md`](../specs/2026-12-18-fluorita-rust-design.md). Look: <https://claude.ai/artifact/6Kde72zwDvYV5RXYmfL9jz> (G1, V1, T1, E2; music, trim and states boards). Qt inventory (sizes, copy, keys): `/home/toni/CODIGO/docs/planes/2026-12-18-fluorita-preview-artefactos/inventario-qt.md`. Precedents: [`2026-12-18-grafita-rust-plan.md`](2026-12-18-grafita-rust-plan.md), [`2026-12-16-magnetita-rust-plan.md`](2026-12-16-magnetita-rust-plan.md).

## Global Constraints

- Repo `/home/toni/CODIGO/CELESTINA`. One session, one worktree: `sh scripts/worktree.sh open suite FLU-RUST-1` (the design worktree `fluorita-FLU-RUST-1` carries only the spec and this plan). Never edit the canonical checkout. `python3 scripts/agent-context.py PATH` and `code-map PATH` before an area, then `rg`.
- Ledger: one row in TRK-1 (`docs/plans/active/2026-11-25-cel-tracks-docs.md`), id `FLU-RUST-1`, prefix `suite:`, born `active`, evidence `docs/evidence/2026-12-DD-flu-rust-1.md`; columns as the `MAG-RUST-1` row. Subjects `suite-maintenance:`. Landing is the author's: `python3 scripts/land-unit.py unit/suite/FLU-RUST-1 --kind maintenance`; the session never lands or pushes.
- Deliveries (`docs/standards/verification.md`, "Deliveries"): a chunk is a commit checked only with `cargo check -p <crate>` (or `--manifest-path`) and filtered tests of what it touched. Battery, `/simplify`, review, landing: once, all chunks done. Any extra landing: ask the author first.
- **No smoke, no nest, no screenshots, nothing in the background** (author, 2026-12-17). No smoke phase added. New code stays in zones the smoke map already claims (spec, Constraints). Evidence says no smoke ran and lists what nobody saw on screen.
- Machine: `CARGO_BUILD_JOBS=3`; at most two sessions compiling (Calcita and Siderita run beside: ask the coordinator `local_c4cca705` before the battery); hand over only with load < 8. Never kill a process found by looking up a parent pid.
- Never run `fluorita`, `fluorita-rust`, `ffmpeg` against user files, or any app (even `--help`) against the real session. Tests use temporary dirs and the engine's fakes. No release build.
- Ownership: never write `celestina-wayland/src/data_device.rs`, `foreign.rs` (Siderita) or `calcita*`. Shared files this plan may write (granted): `celestina-ui` and `celestina-wayland/src/input.rs` for the pointer area, `celestina-app` (`app.rs`, `host.rs`, `host/windows.rs`, new `grid.rs`, new controls), `celestina-app-kit` (`window.rs`, new `media.rs`), `celestina-video`, `celestina-image`, `celestina-paint`, `celestina-style/icons/{circle,square,rotate-cw}.svg`, `celestina/Cargo.toml` (image features). Anything else shared: ask the coordinator.
- **Decisions (author, 2026-12-18):** HEIC/AVIF/JXL through the `ffmpeg` child (chunk 6), `image` features `gif`, `bmp`, `ico`, `tiff` (chunk 6), edit raster on femtovg offscreen (chunk 7).
- New dependencies: none without the author's approval.
- No `unsafe`. No production `unwrap`/`expect`/`panic!`, no `#[allow]`. New source files start with a 1–2 line header; comments only say what the code does not (`docs/standards/architecture.md`, "Comments"). Every dependency justified in a manifest comment.
- Copy Spanish in `fluorita/rust/src/copy.rs` (head `language-contract: product-copy`), from the Qt strings (`fluorita/src/**/copy.rs`, `fluorita-core` copy, `fluorita/qml`; inventory lists them) unless the spec's "Copy changes" changed them. Spanish in docs only as quoted code-span literals.
- No token change: missing values are named constants marked `"token candidate"` (cell min 170, gap 8, transport 680×52, capsule 40, strip frame 72×48, idle 2500 ms, glance 700 ms, trim track 52, handle 14, crop dim 0.45).
- Root `AGENTS.md` at its budget: add nothing without removing as much.
- Strangler: Qt stays the installed `fluorita` (and `org.mpris.MediaPlayer2.fluorita`, `org.celestina.Fluorita`); Siderita untouched; `fluorita-qt`, `RenderHandle` and every engine API Siderita uses stay.
- Subagent prompts start `"Responde en modo caveman: frases cortas, sin relleno"`; carry the chunk text, files, these constraints and commands; say not to read `docs/contracts/landing.md`, the ledger, the root `AGENTS.md` whole, or write plans; they run only `cargo check` and filtered tests and report what they did not verify. No `effort` on subagents.

## Review Focus

- A film opened, closed and reopened fast, and a glance started while the stage plays: one `Player` per window, the old render context dropped before its client, no texture leak (`one_player_per_window`, `closing_drops_render_context_before_client`).
- A 6120×8160 HEIC with an orientation tag in a grid of 600 HEIC: grid scrolls with cells pulsing, at most one `ffmpeg` child, thumbnails cached once, no decode on the loop thread (`heic_decodes_through_one_child_at_a_time`, `scrolling_cancels_offscreen_requests`).
- Edit with crop + arrow + text, then «Guardar ambas»: saved pixels match the on-screen overlay (same walk), original in the Trash only after the copy exists (`overlay_and_raster_share_the_walk`, the engine's existing replace-ordering tests in `edit.rs`).
- Close the edit window with changes, dismiss the dialog with `Esc`: nothing saved, window stays; a second `--edit` for the same file raises it (`escape_keeps_the_edit_window`, `second_edit_request_raises`).
- Seek on a slow file: the bar shows the pending mark until the engine confirms; the clock never jumps back (`pending_seek_holds_until_confirmed`).
- Siderita and Magnetita after the toolkit and engine additions: same test counts.

## Deliveries → chunks

| Delivery | Chunks | Landings |
|---|---|---|
| FLU-RUST-1 · toolkit + app ready for validation | 1 second windows with controls; 2 pointer area; 3 grid and media cell; 4 stage, chrome, transport; 5 player on a client, engine additions; 6 still formats; 7 offscreen raster; 8 package, guards, icons; 9 library window; 10 stage and playback; 11 batch, dialogs, states, drop; 12 edit; 13 trim; 14 docs and run script | 1 |
| FLU-RUST-2 · switch and Qt window removal (author's word) | 15 switch; 16 removal | 1 |

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| Session FLU-RUST-1 | Opus 5.5 | medium | toolkit host, GL lifetimes, two consumers |
| 1 second windows | Opus (session) | high | host routing, focus, IME, modal per surface |
| 2 pointer area | Opus (session) | medium | hit routing, capture, cursor shapes; three consumers |
| 3 grid, cell | Sonnet 5.5 (subagent) | medium | over `list` |
| 4 stage, chrome, transport | Sonnet 5.5 (subagent) | medium | views + host-free maths |
| 5 player on a client | Opus (session) | high | libmpv lifetimes across threads |
| 6 still formats | Sonnet 5.5 (subagent) | high | hostile input, child bounds |
| 7 offscreen raster | Opus (session) | medium | GL target, readback, tiling |
| 8 package, guards, icons | Sonnet 5.5 (subagent) | medium | Grafita/Magnetita pattern |
| 9 library, 11 batch/dialogs/states | Sonnet 5.5 (subagent) | medium | views over the base, engine as today |
| 10 stage and playback | Opus (session) | medium | engine reports ↔ player ↔ MPRIS |
| 12 edit, 13 trim | Sonnet 5.5 (subagent) | high | many states; save ordering kept in the engine |
| 14 docs | Sonnet (session) | medium | text |
| `.R` review | Sonnet 5.5 for 1, 2, 5, 7, 10; Opus 5.5 for the rest | high | a model other than the implementer; `/code-review` |
| Session FLU-RUST-2 | Sonnet 5.5 | medium | moves and removals |

Raise reasoning before model. Evidence records model, reasoning, rounds and defects per chunk.

---

## Delivery FLU-RUST-1

### Chunk 1: second windows with controls

**Files:** `celestina/crates/celestina-app-kit/src/window.rs`; `celestina/crates/celestina-app/src/{app.rs,host/windows.rs,host.rs}` (+ `host/windows/tests.rs`); gallery `examples/gallery.rs` (a "second window" button opening a controls window with a field, a menu and a modal).

**Interfaces (produced):**
- `SecondWindowSpec { title, size, min_size, input: WindowInput }`, `enum WindowInput { Raw, Controls }`, `Default` = `Raw` (Magnetita's mirror unchanged; its call sites gain `..Default::default()` or `input: WindowInput::Raw`).
- `App::window_event(&mut self, id: WindowId, ev: UiEvent, cx: &mut AppCx<'_>)` (default no-op) for `Controls` windows; `App::window_close_requested(&mut self, id: WindowId, cx) -> bool` (default `true`).
- `AppCx::close_window(id)`, `raise_window(id)`, `set_window_title(id, &str)`; `AppCx::focus`, `open_menu`, `open_modal`, `show_notice` take the target from the window whose event is being handled (a `Controls` window has its own layers).
- `ViewCx::window() -> Option<WindowId>` so `window_view` builds per window.

- [ ] Characterise: `cargo test --manifest-path magnetita/Cargo.toml`, `cargo test -p celestina-app`; record counts.
- [ ] Failing tests: `raw_windows_still_get_raw_input`, `controls_window_routes_clicks_to_its_buttons`, `focus_and_keys_stay_in_their_window`, `a_field_in_a_second_window_takes_text_and_preedit`, `a_modal_in_a_second_window_scrims_only_it`, `close_request_can_be_refused`, `raise_and_retitle_reach_the_surface`, `two_controls_windows_keep_separate_focus` (Calcita's case).
- [ ] Implement by reusing the main window's `Layer` routing per `SecondWindow` (no second copy of hit test or focus code); `cargo check -p celestina-app -p celestina-app-kit`, filtered tests; Magnetita count unchanged. Commit `suite-maintenance: Let an app's second windows carry controls`.

### Chunk 2: pointer area

**Files:** `celestina/crates/celestina-ui/src/{view.rs,tree.rs,input.rs,interaction.rs,reconcile.rs,paint.rs,lib.rs}` (new `ViewKind::PointerArea`, routing, `UiEvent::Pointer`), new `celestina-ui/tests/pointer_area.rs`; `celestina/crates/celestina-wayland/src/input.rs` (`CursorShape` gains `Grab`, `Grabbing`, `Crosshair`, `Move`, `EwResize`, `NsResize`, `NotAllowed`, mapped to `wp_cursor_shape_v1`; the shell's three shapes unchanged); new `celestina/crates/celestina-app/src/controls/pointer_area.rs` (+ tests), `controls/mod.rs`, `host.rs` (cursor while hovered or captured); gallery section "pointer area" (a pan box and a rubber band).

**Interfaces (produced):** spec §Shared pieces, row "Pointer area" (exact types there).

- [ ] Check the binding: the `wp_cursor_shape_v1` shape enum in the `wayland-protocols` version in `celestina/Cargo.lock` has `grab`, `grabbing`, `crosshair`, `move`, `ew_resize`, `ns_resize`, `not_allowed`; a shape it lacks, or a compositor without the global, falls back to `Default` (test `missing_shapes_fall_back_to_default`).
- [ ] Characterise: `cargo test -p celestina-ui`, `cargo test -p celestina-app`; record counts.
- [ ] Failing tests: `press_move_release_arrive_node_local`, `capture_keeps_drag_outside_the_rect`, `release_outside_reports_negative_and_beyond_positions`, `cursor_regions_switch_the_shape_on_the_same_motion`, `regions_fall_back_to_the_area_cursor`, `ctrl_wheel_reports_ctrl`, `escape_cancels_a_capture`, `wheel_carries_modifiers_and_notches`, `double_click_counts_two`, `cursor_follows_hover_and_drag`, `an_interactive_child_takes_its_own_hits`, `right_button_ignored_unless_in_mask`, `the_shell_cursor_shapes_are_unchanged`.
- [ ] Implement; `cargo check -p celestina-wayland -p celestina-ui -p celestina-app`, filtered tests; counts unchanged. Commit `suite-maintenance: Add a pointer area to the UI toolkit`.

### Chunk 3: grid and media cell

**Files:** new `celestina/crates/celestina-app/src/grid.rs` (+ `grid/tests.rs`), `lib.rs`; new `controls/media_cell.rs` (+ tests), `controls/mod.rs`; gallery section with 2 000 generated cells.

**Interfaces (produced):**
- `GridLayout { min_cell: f32, gap: f32, aspect: f32 }`; `GridLayout::columns(&self, width: f32) -> usize` = `max(2, floor((width + gap) / (min_cell + gap)))`; `cell_size(width) -> (f32, f32)`.
- `GridState::new()`, `cursor() -> Option<usize>`, `set_cursor`, `scroll_mut()`, `key(&mut self, key: ListKey, cols: usize, count: usize, viewport_h: f32, layout: &GridLayout, width: f32) -> ListOutcome` (arrows in 2-D, `Home`/`End`, `PageUp`/`PageDown` by visible rows).
- `grid(key: Key, state: &GridState, count: usize, layout: &GridLayout, viewport: (f32, f32), build_cell: impl FnMut(usize, (f32, f32)) -> View) -> View` over `list(.., Rows::Uniform { count: rows, height: cell_h + gap }, ..)`.
- `MediaCell { thumb: ThumbState, duration: Option<Duration>, missing: Option<MediaKind>, selected: bool, show_check: bool, cursor: bool, glance: Option<GlanceLook> }`, `GlanceLook { picture: Option<ImageHandle>, progress: f32 }`; `media_cell(key, &MediaCell, size) -> View`; events `Open`, `ToggleSelect`, `Menu`.

- [ ] Failing tests: `columns_follow_width_with_two_at_least` (w 420 → 2, 960−208 → 4 at 170/8), `only_visible_rows_are_built`, `arrows_move_in_two_dimensions`, `down_from_last_row_stays`, `page_down_moves_by_visible_rows`, `cells_keep_their_key_across_refresh`, `duration_pill_formats_m_ss_and_h_mm_ss`, `checkbox_shows_on_hover_selected_or_selecting`, `missing_cell_is_dimmed_with_glyph`, `selected_cell_has_ring_and_wash`.
- [ ] Implement; `cargo check -p celestina-app`, `cargo test -p celestina-app grid media_cell`. Commit `suite-maintenance: Add a virtual grid and a media cell to the app toolkit`.

### Chunk 4: stage, chrome, transport

**Files:** new `celestina/crates/celestina-app-kit/src/media.rs` (+ `media/tests.rs`), `lib.rs`; new `celestina/crates/celestina-app/src/controls/{media_stage.rs,media_chrome.rs,transport.rs}` (+ tests), `controls/mod.rs`; gallery section with a still and a fake transport.

**Interfaces (produced):**
- kit: `ZoomState { level: f32, centre: (f32, f32) }` with `MIN = 1.0`, `MAX = 8.0`, `wheel(&mut self, notches: f32, anchor: (f32, f32), view: Size, picture: Size)` (×1.15 per notch, anchored), `toggle(&mut self, at, view, picture)` (fit ↔ 2.0), `pan(&mut self, d: (f32, f32), view, picture)` (clamped), `is_fit()`, `transform(view, picture) -> Rect`, `settled_since(&self) -> Option<Instant>` (for the 250 ms re-sharpen).
- kit: `IdleClock::new(Duration::from_millis(2500))`, `poke(now)`, `pin(reason: Pin)` / `unpin(reason)` (`Pin::{Paused, Menu, Focus}`), `visible(now) -> bool`, `next_deadline(now) -> Option<Instant>`.
- kit: `GrowFrom::new(from: Rect, to: Rect, duration: Duration::from_millis(200))`, `at(now) -> (Rect, f32 /*radius*/)` (12 → 0, `curveStandard`), `reverse()`; `reduced_motion` → instant.
- app: `media_stage(key, picture: Option<ImageHandle>, ambient: Option<ImageHandle>, zoom: &ZoomState, clip: Option<(Rect, f32)>, chrome: Vec<View>, chrome_opacity: f32) -> View` (ambient blurred σ 12, brightness −0.30, saturation −0.20, fade 350 ms).
- app: `media_capsule(key, children) -> View` (`mediaScrim`, ink `mediaScrimInk`, height 40), `media_arrow(key, Dir) -> View`, `filmstrip(key, frames: &[(Key, ThumbState)], current: usize) -> View` (72×48, radius 6, current inset 2 px `accent`).
- app: `TransportModel { position, duration, buffered: Option<Duration>, pending_seek: Option<Duration>, playing, volume: f32, muted, frame_button: bool }`; `transport(key, &TransportModel, width) -> View` (min(680, w − 32), height 52); `TransportEvent::{PlayPause, Seek(Duration), Volume(f32), Mute, Frame, Streams}`.

- [ ] Failing tests: `wheel_zoom_keeps_the_anchor_fixed`, `zoom_clamps_between_1_and_8`, `double_click_toggles_fit_and_2x_at_point`, `pan_cannot_leave_the_picture`, `idle_hides_after_2500ms_unless_pinned`, `motion_brings_chrome_back`, `grow_goes_from_cell_to_window_in_200ms`, `reduced_motion_grows_at_once`, `pending_seek_holds_until_confirmed`, `seek_bar_click_reports_time`, `transport_width_caps_at_680`, `filmstrip_marks_the_current_frame`, `chrome_uses_media_scrim_not_pill_fill`.
- [ ] Implement; `cargo check -p celestina-app-kit -p celestina-app`, filtered tests. Commit `suite-maintenance: Add the media stage, chrome and transport to the app toolkit`.

### Chunk 5: player on a client, engine additions

**Files:** `celestina/crates/celestina-video/src/player.rs` (+ tests); `celestina-rs/crates/fluorita-engine/src/{session.rs,backend.rs,frame.rs}` (+ `tests/`).

**Interfaces (produced):**
- `Player::attach(client: libmpv2::Mpv, cx: &VideoCx<'_>) -> Result<Player, VideoError>`: render context on the given client; `Player` holds the client; drop order render context → client; the core is the engine's. `Player::new` unchanged.
- `EngineSession::client(&self) -> Option<libmpv2::Mpv>` (default `None`; `MpvSession` over `Instance::client`, `None` after close); `SessionRequest::embedded_video()` keeps meaning "a host renders".
- `frame::stills(path: &Path, count: usize, height: u32, cancel: &CancellationToken) -> EngineResult<Vec<Rgba>>` for the trim track (existing `ffmpeg` child rules, `-vf fps,scale`, rawvideo on stdout, size cap).

- [ ] Characterise: `cargo test -p fluorita-engine`; `cargo check --manifest-path siderita/Cargo.toml`; `cargo test --manifest-path magnetita/Cargo.toml` counts.
- [ ] Failing tests: `a_client_handle_outlives_nothing_after_close` (engine, fake core), `closing_drops_render_context_before_client` (video, drop-order probe), `one_player_per_window` (app-level helper in chunk 10 reuses it), `stills_are_bounded_and_cancellable` (engine, fake child).
- [ ] Prove `create_render_context` on a client handle: the existing `celestina-video` GL test harness (`tests/`, headless EGL when available, else `#[ignore]` with the reason) loads a 1 s generated file through an engine session and renders one frame. If it cannot work without changing `MpvSession` beyond additions, stop and ask the coordinator (spec, "Settled").
- [ ] Implement; `cargo check -p celestina-video`, `cargo check -p fluorita-engine`, filtered tests; Siderita check passes. Commit `suite-maintenance: Let a video picture render an engine session's client`.

### Chunk 6: still formats

**Files:** `celestina/crates/celestina-image/src/{lib.rs,external.rs}` (+ tests); `celestina/Cargo.toml` (`image` features `gif`, `bmp`, `ico`, `tiff`; comment rewritten with the audited list).

**Interfaces (produced):** `decode_thumbnail_file` / `decode_cover_file` / new `decode_fitted_file(path, max_px: (u32, u32)) -> Result<Decoded, DecodeError>` accept `gif bmp ico tif tiff` (first frame) in-process and `heic heif avif jxl` through `external::decode(path, max_px, Budget { time: 10 s, bytes: MAX_TARGET_PIXELS * 4 })`: `/usr/bin/ffmpeg -nostdin -v error -i PATH -frames:v 1 -update 1 -vf scale=W:H:force_original_aspect_ratio=decrease -f rawvideo -pix_fmt rgba -` with orientation applied by ffmpeg; one child at a time per process (a mutex), killed on budget or cancel; `DecodeError::Unsupported` when `ffmpeg` is missing.

- [ ] Failing tests: `gif_bmp_ico_tiff_decode_first_frame`, `heic_decodes_through_one_child_at_a_time` (fake binary path via test hook), `a_slow_child_is_killed_at_budget`, `oversized_output_is_refused`, `missing_ffmpeg_reports_unsupported`, existing bounds tests unchanged.
- [ ] Implement; `cargo check -p celestina-image`, `cargo test -p celestina-image`. Commit `suite-maintenance: Decode more still formats for the apps`.

### Chunk 7: offscreen raster

**Files:** `celestina/crates/celestina-paint/src/{offscreen.rs,lib.rs}` (+ tests).

**Interfaces (produced):** `Painter::render_offscreen(&mut self, size: (u32, u32), draw: impl FnOnce(&mut Painter)) -> Result<Rgba8Image, PaintError>`: framebuffer of `size` when within `GL_MAX_TEXTURE_SIZE`, else tiles of that size with `draw` called per tile under a translate; readback to RGBA8, unpremultiplied; no femtovg type in the API.

- [ ] Failing tests: `offscreen_draws_a_rect_where_asked`, `tiles_join_without_seams` (size > max forced by a test limit), `readback_is_unpremultiplied`.
- [ ] Implement; `cargo check -p celestina-paint`, filtered tests (GL harness as chunk 5). Commit `suite-maintenance: Let the painter draw into an offscreen picture`.

### Chunk 8: package, guards, icons

**Files:** `fluorita/rust/{Cargo.toml,Cargo.lock,rust-toolchain.toml}`, `src/{lib.rs,main.rs,app.rs,copy.rs,args.rs,activation.rs,tests.rs}`; `fluorita/rust/org.celestina.FluoritaRust.desktop`; `celestina-style/icons/{circle,square,rotate-cw}.svg` (Lucide, ISC; head as the set's other files); `docs/projects.toml` (fluorita `source_roots` gains `fluorita/rust/src`); `scripts/session-checks.py` (fluorita also `--manifest-path rust/Cargo.toml`, as `MAG-RUST-1`; `scripts/test-session-checks.py`); `scripts/check-lock-alignment.py` `PAIRS` gains `("celestina/Cargo.lock", "fluorita/rust/Cargo.lock")` (+ test); `scripts/activation_contract.py` if it flags the app id; `scripts/language-baseline.tsv` only if the guard asks. The project stays `frozen`; the delivery is `suite` (touches `celestina/crates`).

**Interfaces (produced):** `struct Fluorita: App`; `WindowOptions { size: (960, 640), min_size: (420, 320), drop_mime: Some("text/uri-list"), .. }`; `Args { common: CommonArgs, edit: Option<PathBuf>, paths: Vec<PathBuf> }`; activation name `org.celestina.FluoritaRust`; deps `fluorita-core`, `fluorita-engine`, `celestina-{app,app-kit,ui,paint,video,image,wayland}`, `celestina-tokens`, `celestina-core`, `zbus`.

- [ ] Prove the layout first: `bash scripts/check-architecture-contract.sh`, `python3 scripts/check-lock-alignment.py`, `python3 scripts/check-smoke-paths.py`. A refusal that is not mechanical stops the delivery with the alternative for the author.
- [ ] Failing tests: `the_desktop_entry_names_the_app_id`, `every_icon_control_has_a_label`, `edit_flag_takes_one_path`, `the_new_icons_parse`.
- [ ] Implement the empty window; `cargo check --manifest-path fluorita/rust/Cargo.toml`, filtered tests. Commit `suite-maintenance: Add the Rust window of Fluorita`.

### Chunk 9: library window

**Files:** `fluorita/rust/src/{library.rs,sidebar.rs,topbar.rs,gallery.rs,music.rs,thumbnails.rs,workers.rs,folders.rs,library/{project,detail}.rs}` (`folders.rs`, `library/*` copied from `fluorita/src` unchanged in logic; the Qt copies are deleted in chunk 16, noted in evidence). Spec §Library window is the checklist.

**Rules:** engine worker and library work on threads publishing through the window's `Sender` (pattern of `fluorita/src/library/work.rs`, generations kept); `thumbnails::ensure` lazily for built cells through `celestina-app-kit` `pictures::Loader` (2 decoders), cache naming from `fluorita-engine` `artwork`; search debounce 150 ms; side counts from the catalogue projection; music grouping as `fluorita-core` music projection; split 2/3 : 1/3 when both.

- [ ] Failing tests: `side_list_shows_all_then_roots_with_counts`, `narrow_window_uses_the_rail_and_search_button`, `summary_pluralises_like_qt`, `truncated_scan_adds_the_warning`, `search_filters_after_150ms_and_escape_clears`, `ctrl_click_toggles_and_click_opens`, `selecting_turns_clicks_into_toggles`, `music_rows_group_by_artist_with_numbers`, `playing_row_shows_the_equaliser`, `images_and_music_split_two_to_one`, `scrolling_cancels_offscreen_requests`, `cache_hits_never_decode`, `remove_folder_keeps_files`.
- [ ] Implement; `cargo check --manifest-path fluorita/rust/Cargo.toml`, filtered tests. Commit `suite-maintenance: Add Fluorita's library, gallery and music list`.

### Chunk 10: stage and playback

**Files:** `fluorita/rust/src/{stage.rs,player.rs,glance.rs,streams.rs,mpris.rs,image.rs}` (`mpris.rs`, `image.rs` copied; `BUS_NAME` becomes a parameter: Rust build `org.mpris.MediaPlayer2.fluorita_rust`). Spec §Viewer and player stage.

**Rules:** one `Player` slot per window (stage or glance; opening one closes the other first); engine reports only (`fluorita-core` playback model) drive playing/position/volume; full decode via `decode_fitted_file` at screen × min(zoom, 4) on a worker, thumbnail as poster, `"Cargando…"`; filmstrip ±N items; keys per spec (`M` new); stream menu with decimal-comma speeds; frame save through the existing engine `frame` job; track open shows the cover layout.

- [ ] Failing tests: `opening_grows_from_the_cell`, `escape_shrinks_back_to_the_cell`, `arrows_step_stills_and_seek_films`, `chrome_hides_after_idle_except_paused`, `zoom_resharpens_after_250ms`, `glance_starts_after_700ms_and_is_silent`, `scrolling_stops_the_glance`, `one_player_per_window`, `play_shows_only_after_engine_confirms`, `stream_menu_lists_sections_and_speeds`, `speeds_use_a_decimal_comma`, `track_opens_with_its_cover`, `mpris_uses_the_rust_bus_name`, `playback_error_hides_the_transport`.
- [ ] Implement; checks; commit `suite-maintenance: Add Fluorita's viewer and player`.

### Chunk 11: batch, dialogs, states, drop

**Files:** `fluorita/rust/src/{batch.rs,dialogs.rs,states.rs,drop.rs,menu.rs}`. Spec §States and the batch bar.

- [ ] Failing tests: `item_menu_matches_kind`, `batch_bar_counts_one_and_many`, `batch_runs_with_progress_and_stop`, `batch_trash_goes_through_the_engine`, `first_run_shows_add_folder`, `empty_search_names_folder_and_query`, `scan_error_keeps_folders`, `properties_lists_measures`, `metadata_audio_fields_save_a_copy`, `read_only_metadata_disables_fields`, `drop_shows_the_count_capsule`, `non_local_drops_raise_the_notice`.
- [ ] Implement; checks; commit `suite-maintenance: Add Fluorita's batch bar, dialogs and states`.

### Chunk 12: edit

**Files:** `fluorita/rust/src/{edit.rs,edit/{tools,marks,crop,save,raster}.rs,adopt.rs,recipes.rs,editor_copy.rs}` (`adopt.rs`, `recipes.rs` copied); `activation.rs` gains `Fluorita1.Edit` on `org.celestina.FluoritaRust`. Spec §Edit window.

**Interfaces (consumed):** chunk 1 `WindowInput::Controls`; chunk 2 `pointer_area` (pan, crop drag, mark drag, ink); chunk 7 `render_offscreen`; engine `edit` (`Rasteriser` trait: `raster.rs` implements it over `render_offscreen`, encode on a worker with `image` writers as today's output formats; WebP lossless, noted).

**Rules:** one walk `draw_composition(painter, composition, image_to_view: Transform)` used by the stage overlay and by `raster.rs`; in-window editor from the library, second `Controls` window per file from `--edit`/D-Bus (title `"Editar — NAME"`, 1280×800 ≤ 0.9 screen, min tool width + 32 × 360); a second request for an open file raises it; close with changes → base dialog (three verbs); saved page with drag-out (`celestina-app-kit` drag).

- [ ] Failing tests: `edit_from_library_fills_the_stage`, `edit_flag_opens_a_floating_window`, `second_edit_request_raises`, `saves_are_off_until_a_change`, `crop_drag_shows_size_and_dims_outside`, `escape_cancels_the_crop`, `a_selected_mark_moves_by_drag_and_arrows`, `black_swatch_is_the_sixth_ink`, `text_dialog_places_text`, `overlay_and_raster_share_the_walk`, `escape_keeps_the_edit_window`, `save_both_adopts_into_history`, `format_change_says_png`.
- [ ] Implement; checks; commit `suite-maintenance: Add Fluorita's image editor`.

### Chunk 13: trim

**Files:** `fluorita/rust/src/{trim.rs,trim/{run,track}.rs,trim_copy.rs}` (`trim/run.rs` copied). Spec §Trim.

- [ ] Failing tests: `trim_track_shows_twelve_stills`, `outside_span_is_dimmed`, `handles_move_by_frame_and_shift_second`, `clocks_use_m_ss_comma_mmm`, `play_span_stops_at_end`, `saving_shows_progress_and_cancel`, `container_notice_appears_when_qt_did`, `trim_close_with_changes_asks`.
- [ ] Implement; checks; commit `suite-maintenance: Add Fluorita's video trim`.

### Chunk 14: docs and run script

**Files:** `fluorita/VALIDATION.md` rows `VAL-FLU-RUST-1` (library: folders, counts, search, narrow), `-2` (gallery: G1 cells, selection, glance, 600 HEIC scroll), `-3` (viewer: grow, chrome idle, zoom, filmstrip, arrows), `-4` (player: T1, streams, speeds, frame save, music cover, MPRIS from the shell), `-5` (edit: in-window and `--edit` window, crop, marks, three save verbs, close dialog, drag-out), `-6` (trim), `-7` (batch, dialogs, drop, states); `fluorita/STATUS.md`; `fluorita/AGENTS.md` (the Rust build: no Qt, `celestina-video`, rasteriser over `celestina-paint`; Qt rules hold for the Qt build until the switch); new `fluorita/scripts/run-rust.sh` (release build of `fluorita/rust`, installs `fluorita-rust` and `org.celestina.FluoritaRust.desktop` into `~/.local`, as `fluorita/scripts/run.sh`; the author runs it, the session never does).

- [ ] Commit `suite-maintenance: Add the validation rows and run script of Fluorita in Rust`.

### Delivery FLU-RUST-1, once every chunk is done

- [ ] Ask the coordinator for a build slot. `cargo fmt`; `python3 scripts/session-checks.py celestina`, `... fluorita`, `... siderita`, `... magnetita` (dependents of `celestina-video`, `celestina-app`; `land-unit.py` names the rest by BLD-2 reach: run those it names). Run 1; more than 2 explained. Load < 8.
- [ ] `/simplify` (session, no subagents); `stop-slop` on docs; review `FLU-RUST-1.R` with `/code-review`, cap 2 rounds; evidence: models per chunk, rounds, defects, **no smoke, no nest, no screenshots**, unseen on screen (every window, GL video, ambient blur, grow animation, HEIC speed, portal chooser, drop, MPRIS in the shell, scale 1.5); landing command. The author validates with `fluorita-rust` from `fluorita/scripts/run-rust.sh` beside the Qt build.

---

## Delivery FLU-RUST-2 (only on the author's word)

### Chunk 15: switch

**Files:** `git mv fluorita/rust/* fluorita/` over the removed Qt files (16 first if paths collide); package and binary `fluorita`, app id and activation name `org.celestina.Fluorita`, MPRIS `org.mpris.MediaPlayer2.fluorita`; `fluorita/org.celestina.Fluorita.desktop`; `docs/projects.toml` (`kind = "rust-application"`, `toolchains = ["rust"]`, remove `frozen`, `production_inputs` as Magnetita's Rust entry plus every linked `celestina/crates/*`, `fluorita-core`, `fluorita-engine`, `selenita-core`, `siderita-ops`; drop `fluorita/cpp`, `fluorita/qml`, `fluorita-qt` from Fluorita's lists); `fluorita/scripts/{build,verify,deploy,complete}-production.sh` (verify in the dependent form of `cuprita/scripts/verify-production.sh`); `session-checks.py`, `check-lock-alignment.py`, `activation_contract.py`.

- [ ] Commit `suite-maintenance: Make the Rust build the installed Fluorita`.

### Chunk 16: Qt window removal

**Files:** delete `fluorita/{qml,cpp,build.rs}` and the Qt `src/`; drop `cxx`, `cxx-qt*`; remove `fluorita/scripts/run-rust.sh`; rewrite `fluorita/AGENTS.md`, `README.md`, `STATUS.md`. `celestina-rs/crates/fluorita-qt` and `RenderHandle` stay (Siderita's) until Siderita's switch; its `component_commit_scopes` entry moves to Siderita's project or stays, as the coordinator says.

- [ ] Commit `suite-maintenance: Remove the Qt window of Fluorita`.
- [ ] `cargo fmt`; `session-checks.py fluorita`, `... siderita`; `/simplify`; review `FLU-RUST-2.R` (cap 2); evidence (rollback: last Qt release artifact path; no smoke); landing command.

## Self-review (done)

- Spec coverage: Library window → 9; viewer/stage → 4, 10; transport → 4, 10; shared pieces → 1–7; pointer area → 2 (used by 4, 10, 12, 13); edit → 1, 2, 7, 12; trim → 5, 13; states and dialogs → 11; app structure and moves → 8–13; names until the switch → 8, 10, 12; settled calls (one player, lazy thumbnails, one walk, tests) → 5, 9, 10, 12; decisions 1–3 → chunks 6, 7; validation → 14; switch → 15–16.
- Interfaces: `WindowInput`, `window_event`, `pointer_area`/`PointerEvent`, `GridState`/`grid`, `MediaCell`, `ZoomState`/`IdleClock`/`GrowFrom`, `TransportModel`, `Player::attach`, `EngineSession::client`, `decode_fitted_file`, `render_offscreen` used in 9–13 as defined in 1–7.
- Landings: two, the second on the author's word; no smoke or nest anywhere.
