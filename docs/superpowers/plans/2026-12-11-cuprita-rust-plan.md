# Cuprita in Rust Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Cuprita (the suite's settings and personalization app) written in Rust on `celestina-app`, validated by the author beside the Qt build, then replacing it.

**Architecture:** A second Cargo package `cuprita/rust/` (own workspace root and lockfile, binary `cuprita-rust`) depends by path on `celestina/crates/celestina-app` and on the pure domain crates `cuprita-core` and `celestina-settings`. One `App` value, one model per section, workers per backend sending a `Message` enum. The wallpaper schema moves from `celestina-shell` to `celestina-settings` and a shared decode/thumbnail path feeds a new thumbnail control. The Qt build stays installed until validation passes.

**Tech Stack:** Rust (toolchain pinned by `celestina/rust-toolchain.toml`), `celestina-app` (`App` trait, `View`, `controls`, `menu`, `modal`, `Notice`, `SecretInput`, `scroll_area`), `cuprita-core` (`Network`, `Bluetooth`, `Audio` traits, `Agent`, fakes), `celestina-settings` (`Appearance`, `Look`, `Palette`, `watch`, `follow`), `celestina_core::activation`, femtovg behind `Painter`, the `image` crate `=0.25.6` (png, jpeg, webp).

**Spec:** [`docs/superpowers/specs/2026-12-11-cuprita-rust-design.md`](../specs/2026-12-11-cuprita-rust-design.md) (approved 2026-12-11). Look reference: the preview approved 2026-12-10 ([record](../../evidence/2026-12-10-cuprita-preview.md); its page and sources live outside the repository, and its screenshots are in [`docs/evidence/2026-12-10-cuprita-preview/`](../../evidence/2026-12-10-cuprita-preview/)). Base: [`2026-12-06-app-base-plan.md`](2026-12-06-app-base-plan.md) and [ADR 0015](../../decisions/0015-app-windows-on-the-shell-toolkit.md).

## Global Constraints

- Repo `/home/toni/CODIGO/CELESTINA`, one session worktree per unit opened with `scripts/worktree.sh open <project> <UNIT>` run inside the repo. Run `python3 scripts/agent-context.py PATH` before touching an area. Landings are run by the author only: `python3 scripts/land-unit.py unit/<project>/<UNIT> --kind maintenance`; sessions never land or push.
- No new `unsafe` (only `celestina-wayland/src/egl.rs`, `celestina-lock-verify/src/pam.rs`). No production `unwrap`, `expect`, `panic!`; no `#[allow]` to hide debt.
- Product copy is Spanish, in one file whose head says `language-contract: product-copy`; everything else English. Spanish copy in docs only as a quoted literal in a code span.
- No token or style changes here. A missing token is asked of the identity program (author decides); name each constant that is a token candidate.
- `cargo` with 3 jobs (`CARGO_BUILD_JOBS=3`); at most two sessions compiling at once; with load above about 8 do not repeat full test passes (timing tests fail under load).
- Never run `celestina`, `cuprita-rust` or any app/example (even `--help`) against the real session. Nested niri only through `scripts/nest-run.sh`. A measuring smoke holds the nest lock; never two at once.
- Checks: `python3 scripts/session-checks.py celestina` from the worktree root for shell-workspace units; `cuprita/` units run its own `fmt`, `clippy -D warnings`, `test`. Guard first: `bash scripts/check-architecture-contract.sh`.
- Visible change: the approved preview is the reference; evidence puts screenshots beside it (nested niri, scales 1 and 1.5). A visible difference nobody decided is a defect.
- Review rounds are caps: 2 per unit (3 if it touches security: SET's file locking and R4's secret handling). Final review `U.R` by a model other than the implementer, high reasoning, with `/code-review`. Before it: `/simplify` on the code (in-session, no subagents) and `stop-slop` on docs.
- Subagent and subsession prompts start with "Responde en modo caveman: frases cortas, sin relleno"; they must say what they did not do or could not verify. Do not set `effort` on subagents.
- Ledger rows: shell-workspace units are `CEL-I-NNN` rows of `celestina/docs/plans/active/2026-11-25-cel-tracks.md`; Cuprita units are rows of the project's own register under `cuprita/docs/plans/active/` (prefix `cuprita`, ids `CUP-4-<unit>`); docs-only units are `CEL-TRACKS-DOCS-NN` rows. The session declares its row before editing.

## Review Focus

- Wi-Fi password dialog with a half-typed secret when the window loses the keyboard: wiped, no leak in logs or messages (R4).
- `shell.json` written by Cuprita while the shell is rewriting it, and a `shell.json` that is missing, empty, huge or has unknown keys: other keys survive byte-for-byte in meaning, caps hold (SET).
- A wallpaper folder with an unreadable, huge, truncated or non-image file, a symlink loop, and an empty folder: the grid shows the preview's states and never blocks the loop (IMG, R5).
- A backend gone mid-session (NetworkManager, BlueZ or PipeWire not running, or dropping off the bus): the section shows its error state and recovers when it returns (R2–R4).
- A pairing request arriving while a dialog is open or the window is closed, and two requests at once (`AgentBusy`) (R3).

---

## Decisions on the base's open items

The base's first unit (A1) left seven items for the author. On 2026-12-11 he accepted the recommendation for each. They bind these units; code and values do not change in this plan.

| Item | Decision | Unit |
|---|---|---|
| 1. A role for `compositor_glass_fallback` | Closed: A2 added the role and the window's no-blur backdrop uses it | none |
| 2. A shortcut fires before a focused text field sees the key | Cuprita registers only shortcuts with Ctrl or Alt; no bare letter, Delete or Return | R1 |
| 3. A malformed `appearance.toml` applies the defaults | Cuprita keeps `load_stored`; a load that can fail is a later change to `celestina-settings`. The risk is a `save` that replaces a hand-damaged file with defaults plus the one changed value | R5 |
| 4. Copy, cut and paste match Latin keysyms only; no input-method check | Accepted for a Spanish-only suite. The input method gets a test with the real one | R4 |
| 5. The scroll bar has only its thin resting width | Accepted for the first version; the author looks at it in R1 and says if he wants the wider hover state | R1 |
| 6. A wheel glide starts two frames late | Not fixed; fixed in `celestina-app` only if the author notices it | none |
| 7. No window-size token (the gallery opens at 880 by 640) | Cuprita's opening size is a constant beside its code, listed as a token candidate | R1 |

One more item of A1's list, a focus ring at the viewport's edge that the scroll area may clip, is checked with the keyboard in R2.

---

## Unit overview and order

| Unit | Delivers | Project / row kind | Waits for |
|---|---|---|---|
| D | this plan and the design in the repo | `suite:` docs row | author approval |
| SET | wallpaper schema and `Store` moved to `celestina-settings`, with the lock | shell workspace `CEL-I-NNN`, critical tier | D |
| IMG | shared decode and thumbnail path, thumbnail control in `celestina-app` | shell workspace `CEL-I-NNN` | D |
| R1 | `cuprita/rust/` shell of the app, navigation, hand-off, fake mode, smoke phase | `CUP-4-R1`, critical tier (scripts) | D |
| R2 | Audio | `CUP-4-R2` | R1 |
| R3 | Bluetooth and pairing agent | `CUP-4-R3` | R2 |
| R4 | Red and Wi-Fi password dialog | `CUP-4-R4` | R3 |
| R5 | Apariencia | `CUP-4-R5` | R1, SET, IMG |
| V | validation rows for the Rust build | `CUP-4-V` docs | R2–R5 |
| S | the switch (installed `cuprita`, desktop entry) | `CUP-4-S`, critical tier, author's go-ahead | V passed in full |
| Q | removal of the Qt code | `CUP-4-Q` | S validated |

SET, IMG and R1 run at the same time in separate worktrees (disjoint files). R2→R3→R4 are sequential. R5 may run beside R3/R4 once SET and IMG have landed (it touches only its own section files plus `app.rs` wiring: rebase over R3/R4 landings). Stacked units are rebuilt by cherry-pick after a dependency lands.

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| D | the lighter one | low | docs copy |
| SET | the most capable | high | cross-process file locking, move across crate boundary, security |
| IMG | intermediate | medium | extraction with tests as safety net; decode safety code is existing |
| R1 | the most capable | high | sets the package layout, guards, navigation and every pattern R2–R5 copy |
| R2 | intermediate | medium | clear plan, simplest section |
| R3 | intermediate | high | agent requests and dialogs are the subtle part |
| R4 | intermediate | high | secret handling, several flows |
| R5 | intermediate | medium | depends on SET/IMG interfaces |
| V | the lighter one | low | docs |
| S | the most capable | high | install, desktop entry, PATH lookup, reversibility |
| Q | the lighter one | low | mechanical removal |
| `.R` reviews | a model other than the implementer | high | `/code-review` |

The session models are the author's to confirm before launch; changing a running session's model needs his confirmation.

---

## Unit D: plan and design into the repository

**Files:**
- Create: `docs/superpowers/specs/2026-12-11-cuprita-rust-design.md` (copy of the approved design), `docs/superpowers/plans/2026-12-11-cuprita-rust-plan.md` (this plan).
- Modify: `docs/plans/active/2026-11-25-cel-tracks-docs.md` (row), `cuprita/ROADMAP.md` and `cuprita/STATUS.md` (one line each pointing at the plan).

- [ ] **Step 1:** Open worktree `scripts/worktree.sh open suite CEL-TRACKS-DOCS-<next>`; declare the row.
- [ ] **Step 2:** Copy both documents; fix relative links to repo paths (preview artefacts stay out of the repo, link only the committed screenshots).
- [ ] **Step 3:** Run `stop-slop` over the added prose; run `bash scripts/check-architecture-contract.sh`. Expected: exit 0.
- [ ] **Step 4:** Commit `suite-maintenance: Add the design and plan of Cuprita in Rust`; hand the author the landing command.

---

## Unit SET: the wallpaper section in `celestina-settings`

**Files:**
- Modify: `celestina-rs/crates/celestina-shell/src/settings.rs` (remove the moved items; re-export is not allowed, consumers import from the new owner), `celestina-rs/crates/celestina-shell/Cargo.toml`, every shell consumer of `WallpaperSettings`/`Store` (found with `rg "WallpaperSettings|settings::Store" celestina celestina-rs`).
- Create: `celestina-rs/crates/celestina-settings/src/shell_file.rs` (the `shell.json` schema pieces the wallpaper section needs and the `Store`), `celestina-rs/crates/celestina-settings/tests/shell_file.rs`.
- Modify: `celestina-rs/crates/celestina-settings/src/lib.rs`, its `Cargo.toml` (justify each dependency in its comment).

**Interfaces:**
- Produces (in `celestina_settings::shell_file`): `WallpaperSettings` (folder, `Mode`, per-output images), `Mode`, the caps `MAX_FILE_BYTES`, `MAX_FOLDER_BYTES`, `MAX_OUTPUTS`, `MAX_NAME_BYTES`, `plain_name(&str) -> bool`, `Store` with `stage(&self, change: impl FnOnce(&mut Settings)) -> Pending`, and `with_lock(path) ` semantics below. Names and semantics are the ones in `celestina-shell/src/settings.rs`; this is a move.
- Consumes: nothing new. `celestina-settings` must not depend on `celestina-shell`; the shell depends on `celestina-settings`.

- [ ] **Step 1: Characterise first.** Before moving, list the shell's existing tests for these items (`rg "mod tests" -n celestina-rs/crates/celestina-shell/src/settings.rs`); they move with the code and must pass unchanged in the new crate. Run them on `main` and record the count in the evidence.
- [ ] **Step 2: Write the failing locking test** in `tests/shell_file.rs`: `a_second_writer_keeps_the_first_writers_keys` (two `Store`s on one temp file, one stages `wallpaper.folder`, the other stages `duties.<x>` after the first renamed; both changes survive) and `an_unknown_key_survives_a_wallpaper_write`. Assert on the parsed JSON of the final file.
- [ ] **Step 3: Move** the schema pieces and the `Store` to `shell_file.rs`; make the shell depend on `celestina-settings`; update every import. No re-export from the shell.
- [ ] **Step 4: Implement the lock:** before the atomic rename, `Store` takes `flock(LOCK_EX)` on a sibling `shell.json.lock`, re-reads the file, applies only its own change to the re-read value, writes the temp file, renames, unlocks. Use `rustix` or `std::fs::File::lock` (stable on the pinned toolchain; check) so no `unsafe` is needed. Last write wins per key.
- [ ] **Step 5:** Run `python3 scripts/session-checks.py celestina`. Expected: exit 0, stamp written. Run `scripts/smoke.sh --binary PATH --only wallpaper` with a private release build and the machine calm. Expected: phase passes.
- [ ] **Step 6:** `/simplify`, then review round(s) (cap 3, security); evidence in `celestina/docs/evidence/` listing what ran and what stayed unseen (the live shell following a Cuprita write is a `VAL` row for the author).
- [ ] **Step 7: Commit** `celestina-maintenance: Move the wallpaper settings of shell.json to celestina-settings`; hand the author the landing command (critical tier: say so, ask for calm).

---

## Unit IMG: shared decoding and the thumbnail control

**Files:**
- Read first: `celestina/src/wallpaper/decode.rs`, `celestina/src/wallpaper/thumbnail.rs`.
- Create: where the first task decides (see Step 1): either `celestina/crates/celestina-paint/src/image_decode.rs` or a new crate `celestina/crates/celestina-image`; `celestina/crates/celestina-app/src/controls/thumbnail.rs` (+ `thumbnail/tests.rs`); a gallery section.
- Modify: `celestina/src/wallpaper/{decode,thumbnail}.rs` to delegate (the old path is deleted, not kept), `celestina/crates/celestina-app/src/controls/mod.rs`, `celestina/crates/celestina-app/examples/gallery.rs`.

**Interfaces:**
- Produces: `decode::decode_bounded(path: &Path, limits: Limits) -> Result<Decoded, DecodeError>` and `decode::thumbnail(decoded: &Decoded, max_edge: u32) -> Decoded` (names may follow the shell's; keep its `fstat` regular-file check and size bounds); in `celestina-app::controls`: `thumbnail(key: Key, image: ThumbState, size: Size) -> View` where `ThumbState` is `Loading | Ready(ImageHandle) | Failed`. The app owns the worker that decodes and sends `Ready`.
- Consumes: the tree's `ViewKind::Draw` / an image draw part. If `celestina-ui` has no image part, add the narrowest one and say so in the evidence (it is toolkit work, allowed here).

- [ ] **Step 1: Decide the location with evidence.** `rg "image::" celestina celestina-rs` and the `Cargo.toml` dependency graph; pick the place that adds no dependency cycle and keeps the `image` pin in one manifest. Record the decision and why in the evidence. Prefer `celestina-paint` only if it already depends on image decoding; otherwise a small crate.
- [ ] **Step 2: Failing tests** in the new place: `decodes_png_jpeg_webp`, `refuses_a_non_regular_file`, `refuses_an_image_over_the_limits`, `a_truncated_file_is_an_error_not_a_panic`, `thumbnail_keeps_aspect_and_fits_max_edge`. Reuse the shell's fixtures.
- [ ] **Step 3: Move** the decode and thumbnail code; make the shell delegate; the shell's own wallpaper tests pass unchanged.
- [ ] **Step 4: Thumbnail control** with tests in the `controls/testing.rs` bench style: `loading_shows_the_spinner_state`, `failed_shows_the_unreadable_state`, `ready_draws_the_image_scaled_to_fit`, `selected_state_draws_the_accent_ring`. States and sizes follow the preview's grid (artefact in `2026-12-10-cuprita-preview-artefactos`).
- [ ] **Step 5:** Gallery section; nested-niri screenshots at scale 1 and 1.5 beside the preview's grid. `session-checks.py celestina` exit 0; smoke `--only wallpaper,appwindow` passes.
- [ ] **Step 6:** `/simplify`, review, evidence, commit `celestina-maintenance: Share wallpaper decoding and add the thumbnail control`.

---

## Unit R1: the package, the window, navigation, hand-off

**Files:**
- Create: `cuprita/rust/Cargo.toml` (workspace root, package `cuprita-rust`, bin `cuprita-rust`; every dependency commented; path deps on `celestina-app`, `cuprita-core`, `celestina-settings`, `celestina-core`), `cuprita/rust/Cargo.lock`, `cuprita/rust/src/main.rs`, `app.rs` (the `App` value and `Message`), `nav.rs` (side list and rail), `topbar.rs`, `column.rs` (720 px content column), `copy.rs` (head `language-contract: product-copy`), `fake.rs` (selects `cuprita-core` fakes when `CUPRITA_FAKE=1`), `activation.rs`, `src/tests.rs` or per-module tests; `celestina/scripts/smoke/cuprita.sh` (new phase) and its registration wherever phases are listed (`scripts/smoke.sh --list`).
- Modify: `docs/projects.toml` and the architecture guards only as Step 1 proves necessary.

**Interfaces:**
- Produces: `struct Cuprita` implementing `celestina_app::App` with `type Message = Message`; `enum Section { Audio, Bluetooth, Network, Appearance }` with `Section::ALL` in nav order Red, Bluetooth, Audio, Apariencia (the preview's order: confirm in the artefact) and `fn title(self) -> &'static str` from `copy.rs`; `trait SectionView { fn view(&self, cx: &ViewCx<'_>) -> View; fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) -> bool; fn message(&mut self, msg: SectionMessage, cx: &mut AppCx<'_>); }` each of R2–R5 implements; `enum Message { Audio(audio::Msg), Bluetooth(bluetooth::Msg), Network(network::Msg), Appearance(appearance::Msg), Backdrop(...) }`; `fn spawn_worker<T: Send + 'static>(sender: &Sender<Message>, work: impl FnOnce() -> T + Send + 'static, wrap: fn(T) -> Message)` so every section runs its blocking calls the same way.
- Consumes: `celestina_app::{run, App, AppCx, ViewCx, Sender, WindowOptions, controls::*}`; tokens from IDN-9 (`sidebarWidth` 208, `sidebarRailWidth` 56, `sidebarCollapseBelow` 720, `contentColumnMax` 720).

- [ ] **Step 1: Prove the layout against the guards.** Create the manifest and an empty `main.rs`; run `bash scripts/check-architecture-contract.sh`, `scripts/land-unit.py --help`'s dry check if one exists, and read `docs/standards/verification.md` "Landing tiers". Expected: pass, or a list of rejections. If rejected, adjust guards in this unit when the change is mechanical; otherwise stop and give the author the alternative layout (decision), do not go on.
- [ ] **Step 2: Failing tests** (`cargo test` in `cuprita/rust/`): `nav_lists_the_four_sections_in_order`, `a_click_on_a_nav_item_selects_its_section`, `ctrl_1_to_4_select_sections` (shortcuts), `width_under_720_shows_the_rail_not_the_list`, `the_column_is_at_most_720_wide_and_centred`, `the_top_bar_shows_the_sections_title`, `fake_mode_is_chosen_by_the_environment_variable`.
- [ ] **Step 3: Implement** `main.rs` (`celestina_core::activation::claim_or_exit` under the name `org.celestina.Cuprita` is NOT used yet while the Qt build owns it: use `org.celestina.CupritaRust` during validation and change to the real name in S; the name is one constant in `activation.rs`), `app.rs`, `nav.rs`, `topbar.rs`, `column.rs`. The window follows `appearance.toml` through the base's follower. Sections are placeholders showing their title until R2–R5.
- [ ] **Step 4: Smoke phase** `cuprita` in `celestina/scripts/smoke/cuprita.sh`, modelled on `appwindow.sh`: starts `cuprita-rust` with `CUPRITA_FAKE=1` in the nest the way the shell would (found on `PATH` by the name given), checks the window is listed, Ctrl+2 moves the section (observed through the process exit code or a `--metrics` hook, as `appwindow.sh` does), exits 0 after `--exit-after N`. A second launch while it runs raises it and exits 0 (single instance).
- [ ] **Step 5:** nested-niri screenshots at scales 1 and 1.5 (wide, rail, with the backdrop and `hairlineWindow`) beside the preview's frames. Run the package's `fmt`, `clippy -D warnings`, `test`; `session-checks.py celestina` if any shell-workspace file changed; smoke `--only cuprita`.
- [ ] **Step 6:** `/simplify`, review, evidence (what is not seen: real session), commit `cuprita-maintenance: Add the Rust window of Cuprita with navigation and hand-off`; hand the author the landing command (critical tier).
- [ ] **Step 7: Decisions on the base's open items** (see the section above). Register only shortcuts that use Ctrl or Alt. Keep the opening window size as one named constant in `main.rs` or `app.rs`, with a comment that it is a token candidate. Put a screenshot of a long list showing the scroll bar at its resting width in the evidence and ask the author whether he wants the hover state.

---

## Unit R2: Audio

**Files:** Create `cuprita/rust/src/audio/{mod.rs,view.rs,worker.rs,tests.rs}`; modify `app.rs`, `copy.rs`.

**Interfaces:**
- Consumes: `cuprita_core::audio::Audio` (the trait; read its methods and `volume.rs`/`wpctl*.rs`), `endpoint`/`stream` models from `cuprita_core::model`; R1's `SectionView`, `spawn_worker`.
- Produces: `audio::State`, `audio::Msg { Loaded(Result<Snapshot, AudioError>), VolumeSet{..}, MuteSet{..}, Changed }`; the section as in the preview: output and input `select`, volume `slider` with the mute glyph and the 100 % mark, per-application stream rows with their own mute.

- [ ] **Step 1: Failing tests** against the fake backend: `loads_two_endpoints_and_two_streams`, `slider_change_sets_the_volume_through_the_worker`, `volume_is_capped_as_the_domain_caps_it`, `mute_toggle_flips_the_stream`, `backend_error_shows_the_error_card_and_a_retry_recovers`, `selecting_a_default_sink_calls_the_backend_once`. Keyboard: `left_right_move_the_slider_by_1_percent_and_shift_by_5`.
- [ ] **Step 2: Implement** state, view (built only from base controls; the 100 % mark and glyphs come from the preview), worker (one thread; coalesce slider bursts so a drag sends the last value only).
- [ ] **Step 3:** screenshots (fake mode) beside the preview; checks; `/simplify`; review; evidence; commit `cuprita-maintenance: Add the Audio section of the Rust Cuprita`.
- [ ] **Step 4: Decision on the base's open items.** Tab through the streams list with the keyboard at the end of the viewport; the focus ring of a row at the edge may be clipped by the scroll area. Record what you see in the evidence, with a screenshot at scale 1 and 1.5. If it is clipped, report it to the author and do not change the toolkit in this unit.

---

## Unit R3: Bluetooth and the pairing agent

**Files:** Create `cuprita/rust/src/bluetooth/{mod.rs,view.rs,worker.rs,pairing.rs,tests.rs}`; modify `app.rs`, `copy.rs`.

**Interfaces:**
- Consumes: `cuprita_core::bluetooth::Bluetooth`, `cuprita_core::agent::{Agent, AgentRequest, AgentAnswer, AgentBusy}` (`Agent::request`, `answer`, `pending`; `AgentRequest::presentation() -> Option<(&'static str, &str, u32)>`), `celestina-app` `menu`, `modal`, `Notice`.
- Produces: `bluetooth::Msg { Loaded, AdapterPowered(bool), DeviceChanged, Agent(AgentRequest), .. }`; `fn modal(&self) -> Option<View>` for the pairing dialog; section per the preview (adapter switch, paired and nearby lists, connect/disconnect, per-device menu on Menu/Shift+F10 and on click).

- [ ] **Step 1: Failing tests:** `adapter_switch_powers_the_adapter`, `connect_and_disconnect_follow_the_row_state`, `device_menu_offers_connect_forget`, `a_confirm_request_opens_the_dialog_and_enter_answers_yes`, `a_pin_request_collects_digits_and_answers`, `escape_in_the_dialog_answers_cancel`, `a_second_request_while_one_is_open_is_answered_busy` (`AgentBusy`), `a_request_with_the_window_closed_is_cancelled`, `the_scan_stops_when_the_section_is_left` (if the domain scans).
- [ ] **Step 2: Implement.** The agent's bus worker is the one `cuprita-core` provides; requests reach the loop through `Sender`. The dialog is `App::modal`.
- [ ] **Step 3:** screenshots (fake mode) of the list, the menu and the dialog beside the preview; checks; `/simplify`; review; evidence; commit `cuprita-maintenance: Add the Bluetooth section and pairing agent of the Rust Cuprita`.

---

## Unit R4: Red and the Wi-Fi password dialog

**Files:** Create `cuprita/rust/src/network/{mod.rs,view.rs,worker.rs,password.rs,tests.rs}`; modify `app.rs`, `copy.rs`.

**Interfaces:**
- Consumes: `cuprita_core::network::Network`, `celestina_app::{SecretInput, secret_field}`, `App::secret`, `App::secret_changed`, `modal`, `Notice`, `menu`.
- Produces: `network::Msg { Loaded, Joined(Result<..>), Forgotten, Scanning(bool), VpnToggled, Error(..) }`; Wi-Fi switch, network list with signal bars and join/forget, saved connections, VPN rows, wired connection, the password dialog on a `SecretInput` with the hint line and the Connect button disabled until the length is valid (8–63, as the preview shows).

- [ ] **Step 1: Failing tests:** `joining_an_open_network_needs_no_dialog`, `joining_a_secured_network_opens_the_password_dialog`, `connect_is_disabled_until_8_to_63_characters`, `enter_on_a_valid_secret_joins_and_closes_the_dialog`, `the_secret_is_wiped_when_the_keyboard_leaves_the_window`, `the_secret_never_appears_in_a_message_a_log_or_a_debug_print` (assert `Debug` of every message type with a secret redacts it), `a_wrong_password_shows_the_error_in_the_card_and_a_notice`, `forget_removes_the_saved_network`, `vpn_row_has_its_own_switch`, `scan_results_update_in_place_without_losing_the_focused_row`.
- [ ] **Step 2: Implement.** The secret is zeroed after the join call returns or on cancel; the worker receives it by value and never stores it.
- [ ] **Step 3:** screenshots (fake mode) of list, dialog (valid and too-short) beside the preview; checks; `/simplify`; review (cap 3, secret handling); evidence; commit `cuprita-maintenance: Add the Red section and Wi-Fi dialog of the Rust Cuprita`.
- [ ] **Step 4: Decision on the base's open items.** Copy, cut and paste work for Latin keys only; accept that and say so in the evidence. Type and paste into the password field with a real input method in a nested niri if one can run there; if not, list it as unseen for the author's validation row.

---

## Unit R5: Apariencia

**Files:** Create `cuprita/rust/src/appearance/{mod.rs,view.rs,worker.rs,wallpaper.rs,tests.rs}`; modify `app.rs`, `copy.rs`, `fake.rs` (fake folder of fixture images and two fake outputs).

**Interfaces:**
- Consumes: `celestina_settings::{load_stored, save, Appearance, TextScale, Look}`; SET's `celestina_settings::shell_file::{WallpaperSettings, Mode, Store}`; IMG's decode and `controls::thumbnail`; the outputs reader found in Step 1; `env_forces_reduced_motion()`.
- Produces: the section: reduced-motion switch (disabled and explained when forced by the environment), four text sizes (`segmented`, Left/Right walk them), wallpaper tint, wallpaper folder as a typed path in a `text_field` with the thumbnail grid, an image per output (the preview's two-output board) and the fit `segmented`. States: loading, empty folder, unreadable image.

- [ ] **Step 1: Find the outputs source.** `rg "niri|outputs" celestina/src celestina-rs --glob '*.rs'`. If the shell already has a reader of niri's outputs, extract it to a shared place in a small precursor commit of this unit (or ask for a sub-unit); if none exists, add the narrowest one in `celestina-settings`' neighbouring domain crate. Record the decision.
- [ ] **Step 2: Failing tests:** `a_text_size_change_saves_appearance_toml_as_stored` (a forced reduced motion is never saved), `the_switch_is_disabled_when_the_environment_forces_motion`, `the_tint_choice_saves_wallpaper_tint`, `a_valid_folder_lists_thumbnails_loading_then_ready`, `an_empty_folder_shows_the_empty_state`, `an_unreadable_image_shows_the_failed_state_and_does_not_stop_the_rest`, `choosing_an_image_for_an_output_stages_only_that_output`, `the_fit_choice_stages_mode`, `a_relative_or_oversized_folder_is_refused_with_a_notice`, `fake_mode_never_writes_a_file`.
- [ ] **Step 3: Implement.** Writes go through the workers; decoding runs on a worker with a bound on concurrent decodes; thumbnails already shown are kept on re-render.
- [ ] **Step 4:** screenshots (fake mode) beside the preview's Apariencia frames, including the three states; checks; `/simplify`; review; evidence; commit `cuprita-maintenance: Add the Apariencia section of the Rust Cuprita`.
- [ ] **Step 5: Decision on the base's open items.** Read the appearance with `load_stored`, which answers the defaults for a malformed file. Write the risk in the evidence: a save then replaces the damaged file with the defaults and the one changed value. Add a test, `a_malformed_file_is_read_as_defaults_and_saved_as_a_valid_file`.

---

## Unit V: validation rows

**Files:** Create `cuprita/rust/VALIDATION.md` (or the section in `cuprita/VALIDATION.md`) with `VAL-CR-C` Wi-Fi, `VAL-CR-D` Bluetooth, `VAL-CR-E` audio, `VAL-CR-F` appearance and wallpaper (folder, an image per output, the live shell following), `VAL-CR-G` single instance by path, `VAL-CR-H` keyboard and focus. Each is a numbered list of steps the author can run, with the expected result, derived from the Qt rows `VAL-C` to `VAL-F` in `cuprita/VALIDATION.md` plus the new behaviour. Rule written at the top: one failed row blocks S for the whole application. Commit `cuprita-maintenance: Add the validation rows of the Rust Cuprita`.

---

## Unit S: the switch (author's go-ahead required)

**Files:** Modify `cuprita/org.celestina.Cuprita.desktop` (Exec), `cuprita/scripts/{build,verify,deploy,complete,status}-production.sh`, `cuprita/Cargo.toml` and layout (the Rust package moves to the project root over the Qt files per design §4; the Qt code stays in the tree under a name Q removes), `activation.rs` (name `org.celestina.Cuprita`), `docs/projects.toml`, the shell's `PATH` lookup only if needed (it finds `cuprita`).

- [ ] **Step 1:** Start only after the author says V passed in full. Show him the exact diff of installed names first; this changes what his normal `cuprita` is.
- [ ] **Step 2:** Make the switch with one rollback line documented in the evidence (how to restore the Qt `cuprita`). Run the package checks and the smoke phase `cuprita` against the renamed binary.
- [ ] **Step 3:** Landing critical tier; the author runs it and the registered production entries install it. Commit `cuprita-maintenance: Make the Rust build the installed Cuprita`.

## Unit Q: remove the Qt code

Delete the Qt sources, `build.rs`, CXX-Qt dependencies, `qml/`, QML tests and the `qml-tests.sh` script only Cuprita uses (check `celestina-style` consumers with `rg` before touching shared QML: `celestina-style`'s QML lives while one Qt app remains), update README/STATUS/ROADMAP. Starts after the author validated S in his real session. Commit `cuprita-maintenance: Remove the Qt build of Cuprita`.

---

## Self-review (done)

- Coverage: design §5.1 → R1; §5.2 sections → R2–R5; §5.3.1 → SET; §5.3.2 → IMG; §5.3.3 hand-off → R1 (name constant, token follow-up recorded in design); §5.3.4 outputs → R5 Step 1; §5.4 table → overview; §5.5 → V; layout guards → R1 Step 1; the author's block-all rule → V and S.
- Open for the sessions, not guessed here: the exact nav order and icon names (read from the preview artefact, which lives outside the repository), the image part in `celestina-ui` (IMG), the outputs reader (R5), the `flock` API on the pinned toolchain (SET).
- The base's seven open items and their decisions are in "Decisions on the base's open items"; each unit it binds has a step for it.
- Follow-ups kept out of this plan: activation token from the launcher, a file picker (`DIALOG` unit), AT-SPI (`A11Y`), the menu shadow unit, tokens for the constants each unit lists (R1's opening window size included), a `celestina-settings` load that can fail, the hover width of the scroll bar and the late start of a wheel glide, both only if the author asks.
