# Selenita in Rust Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan chunk by chunk. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Selenita (the suite's capture and recording tool) written in Rust on `celestina-app`, with its recording controls in a shell capsule left of the Island, validated by the author beside the Qt build, then replacing it; in three landings.

**Architecture:** Delivery 1 gives the toolkit what Selenita lacks (a hidden start, layer surfaces, a drag source, an icon segmented control, a bounded picture loader) and lifts the pieces Cuprita and Hematita copied. Delivery 2 moves the Qt-free runtime of `selenita/src` into `celestina-rs/crates/selenita-engine`, builds `selenita/rust/` (binary `selenita-rust`) on it and on `selenita-core`, extends `org.celestina.Selenita1` with the recording state, and adds the shell's recording capsule. Delivery 3, on the author's word, switches the installed `selenita` and removes the Qt code.

**Tech Stack:** Rust (toolchain pinned by `celestina/rust-toolchain.toml`), `celestina-app` (`App`, `AppCx`, `View`, `controls`, `ImageCx`), `celestina-wayland` (`RuntimeCtl::create_layer_surface`, `data_device`), `celestina-image` (`decode_cover_file`), `selenita-core`, `celestina_core::activation`, `celestina-settings`, `zbus` 5.

**Spec:** [`docs/superpowers/specs/2026-12-14-selenita-rust-design.md`](../specs/2026-12-14-selenita-rust-design.md) (approved 2026-12-14). Look reference: the preview approved 2026-12-14, version 2, screenshots in [`docs/evidence/2026-12-14-selenita-preview/`](../../evidence/2026-12-14-selenita-preview/). Precedents: [`2026-12-13-hematita-rust-plan.md`](2026-12-13-hematita-rust-plan.md), [`2026-12-11-cuprita-rust-plan.md`](2026-12-11-cuprita-rust-plan.md).

**Before:** the icon labels delivery `LBL-1` ([plan](2026-12-14-icon-labels-plan.md)) has landed: `controls::Label`, `icon_switch` and the label popup exist, and Cuprita's and Hematita's `nav.rs` carry rail labels.

## Global Constraints

- Repo `/home/toni/CODIGO/CELESTINA`. One session and one worktree per delivery: `scripts/worktree.sh open suite SEL-RUST-<n>` run inside the repo; never edit the canonical checkout. Run `python3 scripts/agent-context.py PATH` and `code-map PATH` before touching an area, then `rg`.
- Ledger: one row per delivery in TRK-1 (`docs/plans/active/2026-11-25-cel-tracks-docs.md`), id `SEL-RUST-<n>`, prefix `suite:`, born `active`, linking its evidence `docs/evidence/2026-12-DD-sel-rust-<n>.md`; columns as the `HEM-RUST-Q` row. Commit subjects start `suite-maintenance:`. Landings are the author's: `python3 scripts/land-unit.py unit/suite/SEL-RUST-<n> --kind maintenance`; sessions never land or push.
- Deliveries rule (root `AGENTS.md`, "Compile rules"): a chunk is a commit checked only with `cargo check -p <crate>` (or `--manifest-path`) and filtered tests. Battery, smoke, nest screenshots, `/simplify`, review and landing happen once per delivery, with all its chunks done. `CARGO_BUILD_JOBS=3`; at most two sessions compiling; one smoke at a time; measure and hand over only with load under 8.
- The root `AGENTS.md` is at its budget: add nothing to it without removing as much.
- No new `unsafe`. No production `unwrap`, `expect`, `panic!`; no `#[allow]`. Every new source file starts with a header comment. Every dependency justified in a manifest comment.
- Product copy is Spanish, in `selenita/rust/src/copy.rs` (head `language-contract: product-copy`) and the shell's `copy.rs`, taken from the Qt build's `qsTr()` strings unless the preview changed them; everything else English. Spanish in docs only as a quoted literal in a code span.
- No token change. Missing values are named constants marked "token candidate".
- Never run `celestina`, `selenita`, `selenita-rust`, `cuprita`, `hematita`, the gallery or any app (even `--help`) against the real session; never a real capture or recording. Nests only through `scripts/nest-run.sh` / `celestina/scripts/dev-session.sh --own-bus`, always with `SELENITA_FAKE=1`.
- Visible change: the approved preview is the reference; evidence puts nest screenshots (scale 1 and 1.5) beside the preview's boards. A visible difference nobody decided is a defect.
- Strangler: the Qt build stays the installed `selenita`, the shell's Capture target and Fluorita's `Adopt` peer until the author validates delivery 2 and says to switch.
- Review per delivery: `/simplify` in the session (no subagents), `stop-slop` on docs, then the final review `SEL-RUST-<n>.R` with `/code-review` by a model other than the implementer, high reasoning. Rounds: 2 (the second rereads the fixes only); 3 for delivery 2 (signals to a recording, deletion, a bus API).
- Subagent and subsession prompts start with "Responde en modo caveman: frases cortas, sin relleno"; they say what they did not do or could not verify; they run only `cargo check` and filtered tests. Do not set `effort` on subagents.

## Review Focus

- A recording discarded from the capsule: the first press only arms (3 s), the second deletes the segments and nothing is joined or added to the history; a press after the 3 s only arms again (engine test `discard_deletes_the_segments_and_joins_nothing`, shell test `a_second_press_after_three_seconds_only_arms`).
- `selenita --record` from a key binding with no instance: no toplevel appears, the capsule is the only sign, StopRecording and the capsule's stop both end it, and the preview shows the result (smoke `selenita` phase; app test `a_key_launch_never_shows_the_window`).
- The window hidden, the recording paused through the bus, `Elapsed` frozen while paused and resuming from the same second (`elapsed_excludes_paused_time`).
- The corner preview dragged to Siderita: exactly the file's `text/uri-list` bytes; a drag cancelled at the target is a normal end; the preview's 5 s hold restarts after the drag (`a_cancelled_drop_ends_the_drag_normally`; nest).
- History at 100 entries with files deleted behind Selenita's back: unreadable thumbnails, no panic, Supr on a row moves only that file to the trash, the focus stays in the list (`trash_moves_only_the_focused_row`).
- Cuprita and Hematita after delivery 1: their windows, navigation, workers and arguments behave as before the lift (their existing tests unchanged in count; smoke `cuprita`, `hematita`).

## Deliveries → chunks

| Delivery | Chunks | Landings |
|---|---|---|
| SEL-RUST-1 · what the base lacks | 1.1 top bar and side list lifted; 1.2 worker, fake switch, arguments, activation lifted; 1.3 hidden start and layer surfaces; 1.4 drag source; 1.5 icon segmented control and picture loader | 1 |
| SEL-RUST-2 · the app ready for validation | 2.1 `selenita-engine`; 2.2 package, window, hand-off, fake, guards, smoke; 2.3 capture line; 2.4 recording line and the bus state; 2.5 history; 2.6 corner preview; 2.7 shell capsule; 2.8 validation rows | 1 |
| SEL-RUST-3 · switch and removal (author's word) | 3.1 the switch; 3.2 the Qt removal; 3.3 the shell's leftovers and host notes | 1 |

Total landings for Selenita: 3. With `LBL-1` before it, the program is 4 landings.

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| Session SEL-RUST-1 | Opus 5.5 | medium | Wayland surfaces and a drag source in the toolkit every app uses |
| 1.1, 1.2 | Sonnet 5.5 | medium | mechanical lifts with the compiler and the existing tests as the checklist |
| 1.3 | Opus 5.5 (the session) | medium | hidden start and layer surfaces in the host |
| 1.4 | Opus 5.5 (the session) | high | drag source from the spike, protocol lifetimes |
| 1.5 | Sonnet 5.5 | medium | a control and a moved pool |
| Session SEL-RUST-2 | Opus 5.5 | medium | recording control, a bus API, the shell |
| 2.1 | Sonnet 5.5 | high | moving the recording thread under the Qt build |
| 2.2 | Sonnet 5.5 | medium | the Hematita H1 pattern with lifted parts |
| 2.3, 2.5 | Sonnet 5.5 | medium | views over the engine |
| 2.4 | Opus 5.5 (the session) | medium | recording state, pause, discard, bus properties |
| 2.6 | Sonnet 5.5 | high | layer surface, drag, motion |
| 2.7 | Opus 5.5 (the session) | medium | shell surface, silhouette and blur region, bus watcher |
| 2.8 | Sonnet 5.5 | medium | docs |
| Session SEL-RUST-3 | Opus 5.5 | medium | install, activation name, rollback |
| 3.1–3.3 | Sonnet 5.5 | medium | moves and removals |
| `.R` reviews | the other model family of the implementer | high | `/code-review` |

The estimate is heuristic. Raise the reasoning before raising the model; each delivery's evidence records model, reasoning, rounds and defects per chunk.

---

## Delivery SEL-RUST-1: what the base lacks

### Chunk 1.1: top bar and side list

**Files:** Create `celestina/crates/celestina-app/src/{topbar.rs,nav.rs}` with tests beside them, from `cuprita/src/topbar.rs` and `cuprita/src/nav.rs` (Hematita's are the same but for names and `section.glyph()` against `section.icon()`). Modify `celestina-app/src/lib.rs`; `cuprita/src/{app.rs,lib.rs}` and `hematita/src/{app.rs,lib.rs}` to use them; delete both apps' copies.

**Interfaces (produced):** both take a key prefix argument (the apps' prefixes differ); `celestina_app::nav::{Section, side_list}` with `trait Section: Copy + Eq { fn title(self) -> &'static str; fn icon(self) -> &'static str; }`, the rail under `sidebarCollapseBelow` with LBL-1's rail labels kept; `celestina_app::topbar::top_bar(key, title, trailing: Option<View>, cx)`.

- [ ] **Step 1:** Move the tests first (they keep their names); `cargo test -p celestina-app nav topbar` fails to compile.
- [ ] **Step 2:** Move the code; the two apps implement `Section`. `cargo check -p celestina-app`, `cargo check --manifest-path cuprita/Cargo.toml`, `cargo check --manifest-path hematita/Cargo.toml`; their nav tests by filter. Commit `suite-maintenance: Move the top bar and the side list into the app toolkit`.

### Chunk 1.2: worker, fake switch, arguments, activation

**Files:** Create `celestina-app/src/{worker.rs,mode.rs,args.rs,activation.rs}` with tests; modify both apps' `worker.rs`, `fake.rs`, `args.rs`, `activation.rs` to keep only what differs (Cuprita's `Gate`, Hematita's `Workers`, Hematita's folder argument, Hematita's `Open`).

**Interfaces (produced):** `worker::{spawn_worker(name: &str, ...), run_worker}` (today's bodies, the thread name an argument); `mode::Mode { Real, Fake }` with `Mode::from_env(var: &str)` and `from_value(Option<OsString>)` (only `"1"` is fake); `args::CommonArgs { exit_after, metrics, log_sections }` with `CommonArgs::take(&mut impl Iterator<Item = OsString>) -> Result<CommonArgs, ArgsError>` leaving the rest to the app; `activation::serve(name, on_activate, on_open)` for `org.celestina.Application1`.

- [ ] **Step 1:** Characterise: record each app's test count by module in the evidence.
- [ ] **Step 2:** Move; the apps keep only their differences. Same checks as 1.1 plus `cargo test --manifest-path cuprita/Cargo.toml args fake worker activation` and the same for Hematita. Commit `suite-maintenance: Move the worker, fake switch, arguments and activation adapter into the app toolkit`.

### Chunk 1.3: hidden start and layer surfaces

**Files:** Modify `celestina-app/src/{app.rs,host.rs,lib.rs}`, host tests; `celestina-app/examples/gallery.rs` (`--layer-demo`: a 240×135 layer at the bottom right).

**Interfaces (produced):** `WindowOptions::start_hidden: bool`; `AppCx::{show_window, hide_window, open_layer(LayerSpec) -> LayerId, close_layer(LayerId)}`; `struct LayerSpec { output: LayerOutput /* Focused | Named(String) */, anchors, margins, size, blur: bool }`; `App::layer_view(&self, id: LayerId, cx: &ViewCx) -> Option<View>` (default `None`); a layer's node events reach `App::event`; keyboard interactivity none; the blur region sent in slices as `menu.rs` does.

- [ ] **Step 1: Failing tests:** `a_hidden_start_creates_no_toplevel`, `show_window_creates_it_once`, `a_layer_is_built_from_layer_view`, `a_click_on_a_layer_node_reaches_event`, `closing_the_last_surface_does_not_quit`.
- [ ] **Step 2:** Implement over `RuntimeCtl::create_window`, `create_layer_surface`, `destroy_surface`. `cargo check -p celestina-app`, `cargo test -p celestina-app layer hidden`. Commit `suite-maintenance: Let an app start hidden and open layer surfaces`.

### Chunk 1.4: drag source

**Files:** Modify `celestina/crates/celestina-wayland/src/data_device.rs` (the header's "no drag source is ever made" changes), add a `dnd.rs` drag source ported from the spike's (the patch `/home/toni/CODIGO/docs/parches-prototipos/celestina-spike-video-dnd.patch` and its report `/home/toni/CODIGO/docs/informes-spikes/informe-spike-video-dnd-2026-12-05.md` are on this machine, outside the repository; the patch was cut against the 2026-12-05 tree: read it as the reference and port it, do not apply it); `celestina-app/src/{app.rs,host.rs}`; `celestina-ui` input (`UiEvent::DragEnded`); gallery (`--drag-demo`).

**Interfaces (produced):** `SurfaceCtl::start_drag(serial, mime: &str, payload: Vec<u8>)`; `AppCx::start_drag(key: Key, mime: &'static str, bytes: Vec<u8>)`, valid only during a pointer press on `key`'s node, the drag icon the node's own picture at 50 % opacity; `UiEvent::DragEnded { key: Key, dropped: bool }` where a cancelled drop counts as `dropped: true` and a normal end.

- [ ] **Step 1: Failing tests:** `a_drag_outside_a_press_is_refused`, `a_cancelled_drop_ends_the_drag_normally`, `the_offered_bytes_are_exact`.
- [ ] **Step 2:** Implement without new dependencies. `cargo check -p celestina-wayland -p celestina-app`, filtered tests. Commit `suite-maintenance: Add a drag source to the app toolkit`.

### Chunk 1.5: icon segmented control and picture loader

**Files:** Modify `celestina-app/src/controls/segmented.rs` and tests; create `celestina-app/src/pictures.rs` and tests from the pool in `cuprita/src/appearance/wallpaper.rs` (`DECODERS` = 4, `decode_cover_file`); Cuprita's wallpaper uses it; gallery sections.

**Interfaces (produced):** `controls::segmented_icons(key: Key, items: &[(&'static str, Label)], selected: usize, cx: &ViewCx) -> View` (32 high segments, the chosen icon in `AccentLink`, labels from LBL-1); `pictures::Loader::new(decoders: usize)`, `request(key: u64, path: PathBuf, target_px: (u32, u32))`, `poll(&mut ImageCx) -> Vec<(u64, ThumbState)>`; stale requests dropped by key.

- [ ] **Step 1: Failing tests:** `icon_segments_carry_their_labels`, `arrow_keys_move_the_icon_segment`, `the_loader_runs_at_most_four_decodes`, `an_unreadable_file_gives_the_unreadable_state`, `a_new_request_for_a_key_drops_the_old_result`.
- [ ] **Step 2:** Implement the keyed loader (spec §5.1); rewrite Cuprita's wallpaper scan to request through it, its folder limits (`MAX_TILES`, `MAX_RAW_ENTRIES`) kept in Cuprita; Cuprita's own pool goes. `cargo check -p celestina-app`, `cargo check --manifest-path cuprita/Cargo.toml`, filtered tests. Commit `suite-maintenance: Add icon segments and a bounded picture loader to the app toolkit`.

### Delivery 1, once every chunk is done

- [ ] `cargo fmt`; `python3 scripts/session-checks.py celestina`, `... cuprita`, `... hematita` (run 1).
- [ ] Smoke, one at a time, private build: `--only launcher,appwindow`, `--only cuprita`, `--only hematita`.
- [ ] Nest screenshots of the gallery's new sections (icon segments, layer demo, drag demo to Siderita Qt) at scale 1 and 1.5; Cuprita and Hematita windows unchanged beside their last evidence.
- [ ] `/simplify`; `stop-slop`; review `SEL-RUST-1.R` (cap 2); evidence; landing command, critical tier.

---

## Delivery SEL-RUST-2: the app ready for validation

### Chunk 2.1: `selenita-engine`

**Files:** Create `celestina-rs/crates/selenita-engine/{Cargo.toml,src/lib.rs}`; move with `git mv` from `selenita/src/`: `backend.rs`, `capture.rs`, `picker.rs`, `portal.rs`, `preview.rs` (its Fluorita hand-off), `recorder.rs`, `record.rs`, `flags.rs`. Modify `celestina-rs/Cargo.toml`, `celestina-rs/Cargo.lock`, `selenita/Cargo.toml` (path dep), `selenita/Cargo.lock`, `selenita/src/{main.rs,controller.rs,activation.rs}` (imports), `docs/projects.toml` (selenita: `source_roots`, `commit_roots`, `production_inputs` gain the engine; a `component_commit_scopes` entry `selenita-engine`), `selenita/AGENTS.md` (the boundary names the engine).

- [ ] **Step 1: Characterise** on `main`: `cargo test --manifest-path selenita/Cargo.toml --locked` and `cargo test --manifest-path celestina-rs/Cargo.toml -p selenita-core`; record counts by module.
- [ ] **Step 2:** Move one module at a time, `cargo check -p selenita-engine` after each; tests move with their module.
- [ ] **Step 3: Failing tests** for what the bus needs: `elapsed_excludes_paused_time`, `discard_deletes_the_segments_and_joins_nothing` (engine), `every_state_has_a_bus_name` including `failed` (`selenita-core`). The recording thread exposes no paused-free clock today: add it.
- [ ] **Step 4:** Implement `Elapsed` and `Discard` in the recording thread; `record::State::as_str`. Same counts as Step 1 plus the new tests. Commit `suite-maintenance: Move Selenita's runtime to the selenita-engine crate`.

### Chunk 2.2: package, window, hand-off

**Files:** Create `selenita/rust/{Cargo.toml,Cargo.lock,rust-toolchain.toml}` (package and bin `selenita-rust`), `selenita/rust/src/{lib.rs,main.rs,app.rs,copy.rs,tests.rs}`; `celestina/scripts/smoke/selenita.sh`. Modify `celestina/scripts/smoke.sh` (`phases` gains `selenita` after `hematita`), `scripts/session-checks.py` (`FAST_CHECKS["selenita"]`: fmt, clippy and test with `--manifest-path rust/Cargo.toml`, run from `selenita/`, until delivery 3), `scripts/check-lock-alignment.py` (`PAIRS` gains `("celestina/Cargo.lock", "selenita/rust/Cargo.lock")`), `scripts/activation_contract.py` (the name `org.celestina.SelenitaRust` allowed in `selenita/rust/src/app.rs`).

**Interfaces (produced):** `struct Selenita` implementing `App`; `WindowOptions { start_hidden: true when launched with --screenshot, --record or --record-focused, size (560, 620), min_size (420, 420) }`; one constant `BUS_NAME = "org.celestina.SelenitaRust"`; arguments: `CommonArgs` plus today's `flags.rs` grammar; `--stop` with no instance touches the stop file (`selenita_core::record::request_stop`); `--pick-output` answers before the window and the bus, as today; fake mode from `Mode::from_env("SELENITA_FAKE")` wiring `backend::Fake` and `recorder::Fake`.

- [ ] **Step 1:** Prove the layout against the guards with a manifest and an empty `main.rs`: `bash scripts/check-architecture-contract.sh`, `python3 scripts/check-lock-alignment.py`. A non-mechanical refusal stops the delivery with the alternative for the author.
- [ ] **Step 2: Failing tests:** `a_key_launch_never_shows_the_window`, `activate_shows_and_raises_the_window`, `a_second_launch_forwards_and_exits`, `stop_without_an_instance_writes_the_stop_file`, `fake_mode_is_chosen_by_the_environment_variable`.
- [ ] **Step 3:** Implement the window shell (top bar with its state slot, the tool card and history placeholders). Smoke phase `selenita.sh` modelled on `cuprita.sh` (`# smoke-paths: selenita/rust/ celestina-rs/crates/selenita-engine/ celestina/crates/celestina-app/`): starts `selenita-rust --log-sections --exit-after 30` with `SELENITA_FAKE=1`, one window `org.celestina.SelenitaRust`, keys 1 and 3 log the target, a second launch exits 0 at once, then `selenita-rust --record` with the instance alive starts and `--stop` ends a fake recording.
- [ ] **Step 4:** `cargo check --manifest-path selenita/rust/Cargo.toml`, filtered tests. Commit `suite-maintenance: Add the Rust window of Selenita with its hand-off`.

### Chunk 2.3: the capture line

**Files:** Create `selenita/rust/src/capture/{mod.rs,view.rs,tests.rs}`; modify `app.rs`, `copy.rs`.

Spec §5.2 line 1 and 2: `segmented_icons` for the target (keys 1, 2, 3), the hourglass and `segmented` 0/3/5/10, `icon_switch` copy (on and fixed for a window, label `"niri copia la ventana al portapapeles"` while fixed) and save, the round accent camera button (Enter) showing the countdown, the outputs line while `"Pantalla"` is chosen; the top bar shows the countdown; with no destination the camera is off and says why.

- [ ] **Step 1: Failing tests:** `keys_1_2_3_choose_the_target`, `enter_captures_with_the_delay`, `the_countdown_shows_in_the_button_and_the_top_bar`, `a_window_capture_fixes_the_copy_switch_on`, `no_destination_turns_the_camera_off`, `the_outputs_line_shows_only_for_the_screen`.
- [ ] **Step 2:** Implement over the engine's capture worker. Filtered tests. Commit `suite-maintenance: Add Selenita's capture line`.

### Chunk 2.4: the recording line and the bus state

**Files:** Create `selenita/rust/src/record/{mod.rs,view.rs,tests.rs}`, `selenita/rust/src/bus.rs` and tests; modify `app.rs`, `copy.rs`.

Spec §5.2 line 3 and 4 and the bus: the round record button (R), the clock or the note, the sound switch fixed while recording, the last recording line; `org.celestina.Selenita1` with Capture, ToggleRecording, RecordFocused, StopRecording, Adopt (the `history::adopted` rule), Pause, Resume, Discard, and the properties `State` and `Elapsed` with change signals.

- [ ] **Step 1: Failing tests:** `r_starts_and_stops_a_recording`, `the_portal_note_shows_while_preparing`, `the_missing_muxer_turns_record_off_and_says_why`, `the_sound_switch_is_fixed_while_recording`, `state_and_elapsed_are_published`, `pause_and_resume_through_the_bus`, `discard_through_the_bus_adds_nothing_to_the_history`, `adopt_takes_only_a_direct_file_of_the_two_folders`.
- [ ] **Step 2:** Implement. Filtered tests. Commit `suite-maintenance: Add Selenita's recording line and publish its state`.

### Chunk 2.5: the history

**Files:** Create `selenita/rust/src/history/{mod.rs,view.rs,tests.rs}`; modify `app.rs`, `copy.rs`.

Spec §5.2 history: rows on `list`, thumbnails through `pictures::Loader` (56×34 tiles, decoded at 112×68), the four icon buttons with LBL-1 labels and keys, Enter and Supr on the focused row, empty state, the error notice.

- [ ] **Step 1: Failing tests:** `the_history_lists_newest_first`, `enter_opens_the_focused_row_in_fluorita`, `trash_moves_only_the_focused_row`, `copy_is_offered_only_for_captures`, `a_missing_file_shows_the_unreadable_tile`, `an_empty_history_says_so`.
- [ ] **Step 2:** Implement. Filtered tests. Commit `suite-maintenance: Add Selenita's history`.

### Chunk 2.6: the corner preview

**Files:** Create `selenita/rust/src/preview/{mod.rs,view.rs,tests.rs}`; modify `app.rs`.

Spec §5.2 corner preview: `open_layer` on the focused output, bottom right, margin 24, width 240, height 140–240 by aspect; glass, picture or film glyph and length pill, × on hover, the 5 s hold line (paused under the pointer), in and out motion (`motion.normal`; none under reduced motion); a click edits in Fluorita (the engine's hand-off; on failure the error line stays until dismissed); a drag offers `text/uri-list` of the file.

- [ ] **Step 1: Failing tests:** `the_preview_height_follows_the_aspect_within_140_and_240`, `the_hold_pauses_under_the_pointer`, `a_click_edits_in_fluorita_and_closes`, `a_drag_offers_the_files_uri`, `a_failed_hand_off_shows_the_error`, `a_new_capture_replaces_the_preview`.
- [ ] **Step 2:** Implement. Filtered tests. Commit `suite-maintenance: Add Selenita's corner preview`.

### Chunk 2.7: the shell's recording capsule

**Files:** Create `celestina/src/recording/{mod.rs,watch.rs,view.rs,tests.rs}`; modify `celestina/src/bar/{layout.rs,view.rs,silhouette.rs}` (the capsule left of the Island; its silhouette and its label's in the blur and input regions), `celestina/src/pieces/screenshot.rs` (the camera stays a camera while recording; Primary while recording still stops), `celestina/src/copy.rs`, the Island's model wiring (`celestina/src/island/mod.rs`, where `screenshot::recording` is read today).

**Interfaces (produced):** `recording::watch` subscribes to `org.celestina.Selenita1` `State` and `Elapsed` on the names in `SELENITA_NAMES = ["org.celestina.Selenita", "org.celestina.SelenitaRust"]`; `recording::capsule(state, elapsed, armed, cx) -> View`; calls Pause, Resume, StopRecording, Discard; a click on the time calls `Application1.Activate`. Constants `DISCARD_ARM` = 3 s (token candidate).

- [ ] **Step 1: Failing tests:** `the_capsule_shows_only_while_recording_paused_or_stopping`, `failed_hides_the_capsule`, `it_follows_the_island_when_the_island_widens`, `capsule_labels_wait_500_ms`, `it_sits_left_of_the_island_a_gap_away`, `paused_shows_resume_and_a_still_dot`, `a_first_press_on_discard_only_arms`, `a_second_press_after_three_seconds_only_arms`, `stopping_shows_only_the_spinner`, `the_camera_piece_stays_a_camera_while_recording`, `no_capsule_when_selenita_is_gone`.
- [ ] **Step 2:** Implement; labels drawn under the capsule in the Island's surface. `cargo check -p celestina`, `cargo test -p celestina recording`. Commit `suite-maintenance: Add the recording capsule to the shell's bar`.

### Chunk 2.8: validation rows

**Files:** Modify `selenita/VALIDATION.md` (rows `VAL-SEL-RUST-1..n`: capture each target and delay, record with sound, pause, resume, discard twice, stop from the capsule, the preview drag to Siderita, history actions, key launches without the window, scale 1.5); `selenita/STATUS.md` and `selenita/ROADMAP.md` (one line each).

- [ ] Commit `suite-maintenance: Add the validation rows of the Rust Selenita`.

### Delivery 2, once every chunk is done

- [ ] `cargo fmt`; `python3 scripts/session-checks.py selenita` and `... celestina` (run 1).
- [ ] Smoke, one at a time, private build: `--only selenita`, then `--only bar,appwindow`.
- [ ] Nest (`SELENITA_FAKE=1`), scale 1 and 1.5: the window in each state of the preview's board 6, the sizes of board 7, the corner preview's four states, the capsule's six states over the real bar, a recording of the capsule appearing and of discard's two presses; each beside the preview's board.
- [ ] `/simplify`; `stop-slop`; review `SEL-RUST-2.R` (cap 3); evidence (unseen: real captures and recordings, the real portal, Orca); landing command, critical tier. The author then validates with `selenita-rust` installed beside the Qt build.

---

## Delivery SEL-RUST-3: switch and removal (only on the author's word)

### Chunk 3.1: the switch

**Files:** `git mv selenita/rust/* selenita/` over the removed Qt files (3.2 first in the same branch if the paths collide); package and binary `selenita`; `BUS_NAME` becomes `celestina_core::activation::SELENITA`; `selenita/org.celestina.Selenita.desktop`; `docs/projects.toml` (kind as Hematita's Rust entry: `cargo_manifests = ["selenita/Cargo.toml"]`, toolchains `["rust"]`, inputs without `build.rs`, `qml`, C++); `selenita/scripts/*-production.sh` as Hematita's; `scripts/session-checks.py` (`PACKAGE_CHECKS`); `scripts/check-lock-alignment.py` (the pair's path); `scripts/activation_contract.py` (drop `SelenitaRust`); the smoke phase's app id.

- [ ] Commit `suite-maintenance: Make the Rust build the installed Selenita`.

### Chunk 3.2: the Qt removal

**Files:** Delete `selenita/{qml,build.rs,src/controller.rs,src/main.rs,src/activation.rs,src/appearance.rs}` and the rest of the Qt `src/`, the Qt-only scripts; `selenita/AGENTS.md`, `README.md`, `STATUS.md` rewritten for the Rust build.

- [ ] Commit `suite-maintenance: Remove the Qt build of Selenita`.

### Chunk 3.3: the shell's leftovers and host notes

**Files:** `celestina/src/screenshot/mod.rs` (`RECORDING_TITLE` and the window-title detection go; `recording()` reads the watcher), `celestina/src/recording/watch.rs` (`SELENITA_NAMES` keeps only `org.celestina.Selenita`), `HOST-HYGIENE.md` (the `"Vista previa"` and `"Grabando"` niri rules are obsolete; the author removes them from his `config.kdl`).

- [ ] `cargo check -p celestina`, `cargo test -p celestina recording screenshot`. Commit `suite-maintenance: Drop the shell's window-title recording detection`.

### Delivery 3, once every chunk is done

- [ ] `cargo fmt`; `python3 scripts/session-checks.py selenita` and `... celestina`; smoke `--only selenita`, then `--only bar`; `/simplify`; review `SEL-RUST-3.R` (cap 2); evidence (rollback: the last Qt release artifact path); landing command, critical tier. `VALIDATION.md` row for the author: Fluorita's Adopt still reaches Selenita, key bindings still capture.

## Self-review (done)

Spec coverage: §5.1 → 1.1–1.5; §5.2 engine → 2.1, package → 2.2, window → 2.3–2.5, preview → 2.6, bus → 2.4, capsule → 2.7; §5.3 → 3.1–3.3; §5.4 → 2.1 Step 3. Every test named in Review Focus appears in a chunk. Landings: 3, plus `LBL-1`.
