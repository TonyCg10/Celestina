# Shell Controls Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The shell's switches, level sliders, text buttons, back/eject/rescan buttons, password fields and the glyphs of its bar pieces use the identity direction's §5.5 controls and glyph motion, as the approved preview shows them.

**Architecture:** The controls already exist in `celestina/crates/celestina-app/src/controls/` (units A2 and A3, on main). They read a `ViewCx` that only the window host builds. This plan adds one public seam to `celestina-app`, `ControlSurface`, that any tree owner holds beside its `Tree`; it builds a `ViewCx`, keeps the gliding values, and carries the slider and arrow-group input the host did itself. The shell then depends on `celestina-app` (ADR 0016 amends ADR 0015) and swaps its own controls for the new ones, one surface family per unit. Controls do not move to `celestina-ui` now: Cuprita's plan is editing `celestina-app/src/controls/` in parallel, and the toolkit's own move (ADR 0015 point 4, unit `MOVE`) is the place for that.

**Tech Stack:** Rust (toolchain pinned by `celestina/rust-toolchain.toml`), `celestina-app`, `celestina-ui` (`Tree`, `View`, `UiEvent`), `celestina-paint` (`Theme`, `Role`), `celestina-tokens::generated`. No new dependency except the path dependency `celestina-app` in `celestina/Cargo.toml`.

**Spec:** the approved preview `/home/toni/CODIGO/previews/2026-12-11-shell-controles/index.html` (variant V2 approved by the author on 2026-12-11; copied into the repository by SC0), the identity direction `docs/superpowers/specs/2026-11-26-suite-identity-direction-design.md` §5.5, §5.6, §5.7, and the app-base plan `docs/superpowers/plans/2026-12-06-app-base-plan.md` (A2, glyph motion). Executors read all three.

**Repository:** this one. Read `AGENTS.md`, `celestina/AGENTS.md` and `docs/contracts/landing.md` before the first edit.

## Global Constraints

- Repository text is English. Shell copy stays where it is; no string moves.
- No new `unsafe`. No production `unwrap`, `expect` or `panic!`. No hard-coded colour, size, radius or duration: `Theme` or `celestina_tokens::generated`. A needed value with no token is a request to the author, not a literal.
- A control's look is the approved preview's. Where the stack cannot match it, stop and show the author the difference; a simpler motion is a visible change and needs their word.
- Under reduced motion every glyph change and slider/field transition is instant (`Tree::is_animating`/`ControlSurface::is_animating` false after the change).
- The shell's event keys, `Action`s and the workers' commands do not change: a control swap changes what is drawn and which node takes input, not what a click asks for. Where a key must change, the unit's task says so and its test pins the new key.
- The shell never runs against the live session in tests; nested niri only, through `scripts/nest-run.sh`. The live shell has PID 2865907 and restarts by PID, never `pkill celestina`.
- `cargo` runs with `-j 3`; two sessions compile at most; no build at load average above 8.
- A session works in `scripts/worktree.sh open celestina <UNIT>`, never runs `land-unit.py`, commits only when the author orders it, and gives the author the landing command.
- Every dependency added to a manifest carries a comment that justifies it.
- Cuprita's session edits `celestina-app/src/controls/mod.rs`, `controls/thumbnail*` and `examples/gallery.rs`. SC1 touches `controls/toggle.rs`, `controls/slider.rs`, `controls/button.rs`, `controls/field.rs`, `host.rs`, `app.rs`, `lib.rs` and adds `surface.rs`; it rebases on main before landing and keeps `controls/mod.rs` changes to re-export lines.

## Review Focus

1. A level slider dragged past either end, or a drag that starts on the mute glyph: the level pins 0 or max; a click on the glyph asks to mute and moves no level. Tests in SC3 Task 2.
2. A row whose switch is held (`enabled=false`, e.g. airplane mode held by hardware, Do-Not-Disturb "held"): it takes no click and no focus and the glyph/capsule shows the disabled opacity. Tests in SC2 Task 2.
3. A password field focused while the keyboard leaves the surface (focus lost, session lock): the secret is wiped as today and the dots disappear. Tests in SC5 Task 2.
4. Text scale 1.3 and output scale 1.5: control heights follow tokens, no clipped label or glyph. Tests in SC1 Task 3 (`controls_keep_their_token_size_at_text_scale_1_3` on the seam) and each unit's smoke capture.
5. A bar piece whose glyph state changes while the Island is moving or a sheet is open: the glyph animates without a frame stall and the bar's `is_animating` ends. Test in SC6 Task 1.

## Units, order and ids

Each unit lands as one commit (`land-unit.py`, run by the author). Shell-prefixed units become rows of `celestina/docs/plans/active/2026-11-25-cel-tracks.md`; each takes **the next free `CEL-I-NNN` at the moment its row is declared** (`CEL-I-062` was the last on 2026-12-11). This plan names them by label.

| Label | Prefix | Delivers | Size | Waits for |
|---|---|---|---|---|
| SC0 | `suite` | ADR 0016, architecture row, this plan and the approved preview in the repository | small | the author's approval of this plan |
| SC1 | `celestina` | `ControlSurface`, display-only control variants, the missing glyphs, the secret field over a bare state; the shell depends on `celestina-app` | large | SC0 |
| SC2 | `celestina` | Island switches become glyph-switches and check capsules (Wi-Fi, Bluetooth, Do-Not-Disturb, airplane, VPN) | large | SC1 |
| SC3 | `celestina` | The level panel: capsule sliders with the mute glyph; no "mute" row, no per-app mute button | large | SC2 (shares `island/view.rs`) |
| SC4 | `celestina` | Text buttons (main, cancel, danger, normal) and icon buttons (back, eject, rescan) | large | SC3 |
| SC5 | `celestina` | Password and name fields in the connection step, polkit prompt and keyring prompt | large (security) | SC4 |
| SC6 | `celestina` | Glyph motion on the bar's volume, Wi-Fi, Bluetooth and bell pieces | small | SC1 |

SC2 to SC5 stack in that order (they edit `island/view.rs` and `island/pages/*.rs` in turn). SC6 can run beside them once SC1 lands; it touches `pieces/*.rs` and `bar/*.rs` only.

Kind for SC1 to SC6: SC1 `maintenance`; SC2 to SC6 `feature` unless the author says otherwise (what a person sees changes). The author decides at each landing.

Each unit ends with: `bash scripts/check-architecture-contract.sh`, `python3 scripts/session-checks.py celestina` from the worktree root, an evidence record from `docs/templates/evidence.md` under `celestina/docs/evidence/` (one nest capture of the changed surface beside the preview's matching board, at output scale 1 and 1.5, and the list of visible differences with causes), `/simplify` on the code, one final review with `/code-review` by a model other than the implementer's (two rounds at most; three for SC5), and the landing command:

```sh
python3 scripts/land-unit.py unit/celestina/<UNIT> --kind <kind>
```

Sessions read these memory notes before the first landing request: `celestina-landing-gotchas`, `celestina-landing-gotchas-2`, `celestina-sdd-sessions`, `celestina-landing-tiers`, `celestina-smoke-gotchas`, `build-load-cap`, `niri-melibea-nested-testing`.

Verification is proportional: unit tests on `Tree` without GL for every swapped control, then **one** nest capture per unit; no double smoke, no matrix of scales beyond 1 and 1.5.

## Decisions taken in this plan (the author reviews them with the plan)

1. **Variant V2** (author, 2026-12-11): in Wi-Fi, Bluetooth and Do-Not-Disturb rows the glyph is the switch and moves; airplane mode and VPN use the 44×28 check capsule at the end of the row.
2. **The row stays the control.** The preview let the glyph and capsule take the pointer; in the shell the whole row is interactive today (`Plate::Row`) and every key and `Action` hangs on it. The glyph and capsule are therefore **display-only** inside the row and mirror the row's hover/press/focus; the glyph has no plate of its own and the row's wash is the pointer's mark. This differs from the preview in one detail: the 10 % plate under the glyph. To get the preview's plate, the glyph itself must be the interactive node, which splits the row in two hit areas; say so at plan review if you want that.
3. **Password and name fields become the 34 px box** (radius 10, 2 px focus line); the launcher and sites search pills, tabs, chips, the keyring checkbox, tray/audio check marks, list rows, bar-piece shape and the tray chevron stay.
4. **Brightness slider has no glyph** (`SliderGlyph` has no sun). Adding a sun is SC1's call only if the author asks.
5. **Out of this unit:** notification dismiss (24 px), launcher clear button, media/phone transport (36/44 px), the session menu's "update" button (icon plus text), `select`, `segmented`. They keep their look; they are listed in `ROADMAP`-style follow-ups by SC0.
6. **Heights move:** text buttons 28→32, level slider 23→28/34, switches 20→28; each unit re-derives its page's size from `Theme`/tokens, it does not patch constants.

## File map

| Path | Unit | Responsibility |
|---|---|---|
| `docs/decisions/0016-the-shell-uses-the-suite-controls.md`, `docs/decisions/README.md`, `docs/standards/architecture.md` (row 15), `AGENTS.md` (row 113) | SC0 | the dependency change |
| `docs/superpowers/specs/2026-12-11-shell-controls-preview/index.html`, this plan | SC0 | the approved preview and plan |
| `celestina/Cargo.toml` | SC1 | path dependency on `celestina-app` |
| `celestina/crates/celestina-app/src/surface.rs` (new), `lib.rs`, `host.rs`, `app.rs` | SC1 | `ControlSurface`; the host delegates its slider and group input to it |
| `celestina/crates/celestina-app/src/controls/{toggle,slider,button,field}.rs` | SC1 | display-only variants, `Bell`, `ControlHost` pieces, `secret_text_field_of` |
| `celestina/src/island/view.rs`, `island/pages/{rows,network,bluetooth,notifications,mod}.rs`, `island/menu.rs`, `island/mod.rs` | SC2 | switches |
| `celestina/src/osd/{popup,audio_rows,monitor_rows,surface}.rs`, `island/sheets.rs` | SC3 | level panel |
| `celestina/src/island/view.rs`, `island/pages/{steps,clipboard,notifications,place}.rs`, `notifications/banners.rs`, `polkit/view.rs`, `storage/view.rs` | SC4 | buttons |
| `celestina/src/island/pages/steps.rs`, `island/step_state.rs`, `polkit/view.rs`, `keyring/view.rs` | SC5 | fields |
| `celestina/src/pieces/{volume,level,network,bluetooth,notifications}.rs`, `bar/view.rs` | SC6 | bar glyph motion |

---

## Unit SC0 — Documents

**Files:**
- Create: `docs/decisions/0016-the-shell-uses-the-suite-controls.md`, `docs/superpowers/specs/2026-12-11-shell-controls-preview/index.html` (a copy of the approved preview).
- Modify: `docs/decisions/README.md`, `docs/standards/architecture.md` (the row "Window host and shared controls of Rust applications": drop "the shell does not depend on it", say "the shell uses its controls module and `ControlSurface` only"), `AGENTS.md` (row 113 likewise), the ledger row for this program per `docs/contracts/landing.md`.

**Interfaces:**
- Produces: the decision SC1 relies on: *the shell may depend on `celestina-app`, and only on `celestina_app::controls`, `celestina_app::ControlSurface` and the types they take; it does not use `App`, the window host or `menu`/`modal`/`notice`*. ADR 0016 supersedes ADR 0015 point 3's last sentence and line 74 ("the shell keeps its own buttons, switches and menus") for buttons and switches only; menus stay. It names unit `MOVE` as the end of the dependency.

- [ ] **Step 1:** Write ADR 0016 (context: the approved preview and this plan; decision; consequence: the shell binary links the window host; alternative rejected: moving the controls to `celestina-ui` now, because Cuprita edits them in parallel and `MOVE` owns that).
- [ ] **Step 2:** Edit the three index/standard rows; copy the preview.
- [ ] **Step 3:** `bash scripts/check-architecture-contract.sh` passes. Expected: exit 0.

## Unit SC1 — The seam

**Files:** see the file map. Tests: `celestina/crates/celestina-app/src/surface/tests.rs` (new), the existing control tests, `host/tests.rs` unchanged.

**Interfaces:**
- Consumes: `ViewCx` (`celestina-app/src/app.rs:171`), `Motions`, `LitKeys::of(&Tree, Highlight)`, `Glide`, `Lit` (`motion.rs`); the host's `slide_pointer`, `slide_key`, `group_key` (`host.rs` about lines 897 to 1030).
- Produces (all public, exported from `lib.rs`):

```rust
/// What a surface's views are built with besides its own state.
pub struct SurfaceLook<'a> {
    pub theme: &'a Theme,
    pub size: (f32, f32),
    pub text_scale: f32,
    pub reduced_motion: bool,
}
/// The gliding values, slider registrations and drags of one tree.
pub struct ControlSurface { /* Motions + the slider drag */ }
impl ControlSurface {
    pub fn new() -> ControlSurface;
    /// Builds a view with a `ViewCx` over `tree`'s highlight, calling `Motions::begin` and `end` around it.
    pub fn build<R>(&self, look: &SurfaceLook<'_>, tree: &Tree, now: Instant, f: impl FnOnce(&ViewCx<'_>) -> R) -> R;
    /// A value is in flight, waiting to start, or a phase was read.
    pub fn is_animating(&self, now: Instant) -> bool;
    /// The slider drag of a pointer event: appends `UiEvent::SliderChanged(key, level)` as the host did.
    pub fn pointer(&self, ev: &InputEvent, tree: &Tree, events: Vec<UiEvent>) -> Vec<UiEvent>;
    /// Slider keys and arrow groups: `Some(events)` when the surface took the key, `None` when it did not.
    pub fn key(&self, ev: &InputEvent, tree: &mut Tree) -> Option<Vec<UiEvent>>;
}
// controls::
pub fn icon_toggle_glyph(lit_of: Key, key: Key, glyph: ToggleGlyph, on: bool, size: f32, cx: &ViewCx<'_>) -> View;
pub fn check_capsule_mark(lit_of: Key, key: Key, on: bool, enabled: bool, cx: &ViewCx<'_>) -> View;
pub fn secret_text_field_of(key: Key, state: SecretFieldState, placeholder: &str, error: Option<&str>, cx: &ViewCx<'_>) -> View;
// ToggleGlyph gains `Bell`; SliderGlyph is unchanged.
```

`icon_toggle_glyph` is the glyph and its motion with no plate, no interaction and no focus; its hover/press amounts read `lit_of`. `size` is 20 for rows (`icon::MD`) and 18 for bar pieces (`icon::SM`). `check_capsule_mark` is the capsule with the same rule. `icon_toggle` and `check_capsule` become thin wrappers over them (one body, no copy). `secret_text_field` delegates to `secret_text_field_of`.

### Task 1: `ControlSurface` and the host over it

- [ ] **Step 1: Failing tests** in `surface/tests.rs` on a `Tree` without GL (`celestina_ui::testing`): `a_surface_builds_a_view_that_reads_the_trees_highlight`, `a_glide_asked_for_again_next_frame_travels_and_is_animating_until_it_lands`, `under_reduced_motion_a_changed_target_is_not_animating`, `a_pointer_press_on_a_slider_node_emits_the_level_under_it_and_a_drag_past_the_end_pins_max`, `a_slider_key_steps_and_page_keys_move_a_tenth`, `an_arrow_in_a_group_moves_the_focus_and_activates_the_neighbour`.
- [ ] **Step 2:** `cargo test -p celestina-app --locked surface -j 3`. Expected: FAIL (`ControlSurface` undefined).
- [ ] **Step 3:** Implement `surface.rs` by moving `Motions` use, `slide_pointer`, `slide_key` and `group_key` out of `host.rs`; the host's layers hold a `ControlSurface` and delegate. No behaviour of the host changes.
- [ ] **Step 4:** `cargo test -p celestina-app --locked -j 3`. Expected: every test passes, `host/tests.rs` unmodified.

### Task 2: Display-only variants, `Bell`, the secret field over a state

- [ ] **Step 1: Failing tests** in `controls/toggle/tests.rs`, `controls/field/tests.rs`: `the_glyph_has_no_plate_no_node_input_and_no_focus`, `the_glyph_follows_the_hover_of_the_key_it_mirrors`, `the_bell_tips_dims_and_is_struck_when_on`, `the_bell_does_not_animate_under_reduced_motion`, `the_check_capsule_mark_takes_no_input`, `secret_text_field_of_shows_the_dots_of_a_state_and_the_placeholder_when_empty`.
- [ ] **Step 2:** Run them. Expected: FAIL.
- [ ] **Step 3:** Implement the functions named above. The bell's keyframes are the preview's `k-bell`: tilt −10°, dim to 50 %, strike drawn 100 ms later (see the table in the preview and `desk.css` `.k-bell`).
- [ ] **Step 4:** `cargo test -p celestina-app --locked -j 3`. Expected: pass; the gallery's controls look the same (run the gallery's existing test).

### Task 3: The shell depends on `celestina-app`

- [ ] **Step 1: Failing test** `celestina/tests/dependency.rs` (or the architecture script's existing hook): `cargo tree -p celestina --edges normal` contains `celestina-app`; `the_seam_keeps_token_sizes_at_text_scale_1_3` in `surface/tests.rs` (each control's rect equals its token height at text scale 1.0 and 1.3).
- [ ] **Step 2:** Add the path dependency in `celestina/Cargo.toml` with a comment: "controls and glyph motion of the suite's identity direction; ADR 0016".
- [ ] **Step 3:** `cargo build -p celestina --locked -j 3`, then `python3 scripts/session-checks.py celestina`. Expected: green; the shell's behaviour is unchanged (no call site yet).

## Unit SC2 — Switches

**Files:** `celestina/src/island/view.rs` (delete `switch`, `SWITCH_TRACK`, `SWITCH_KNOB`), `island/pages/rows.rs`, `network.rs`, `bluetooth.rs`, `notifications.rs`, `pages/mod.rs` (`PageCx`), `island/menu.rs`, `island/mod.rs` (a `ControlSurface` for the page tree, the capsule tree and each sheet tree; their `is_animating` includes it).

**Interfaces:**
- Consumes: SC1's `ControlSurface::build`, `icon_toggle_glyph`, `check_capsule_mark`, `ToggleGlyph::{Wifi, Bluetooth, Bell}`.
- Produces: `PageCx<'a>` gains `pub controls: &'a ViewCx<'a>`; `rows::Trailing::Switch { on, enabled }` is replaced by `Trailing::Capsule { on, enabled }`; `rows::Line` gains `pub toggle: Option<(ToggleGlyph, bool)>` (the leading glyph that moves and its on/off); `island::menu` rows use the same.

### Task 1: The seam in the Island

- [ ] **Step 1: Failing tests** in `island/tests/` : `the_island_asks_for_frames_while_a_glyph_is_moving`, `the_island_stops_asking_when_the_glyph_has_landed`, `a_page_view_reads_a_view_cx_over_the_pages_highlight`.
- [ ] **Step 2:** `cargo test -p celestina --locked island -j 3`. Expected: FAIL.
- [ ] **Step 3:** Hold a `ControlSurface` beside `capsule`, `page` and each sheet `Tree` in `Island`; `apply_views` builds `page.view(...)` inside `surface.build(...)`; `wait`/`is_animating` (`island/mod.rs` about line 1211) include `surface.is_animating(now)`; the surface's `pointer`/`key` are called where the Island routes input to that tree.
- [ ] **Step 4:** Same command. Expected: PASS.

### Task 2: Rows

- [ ] **Step 1: Failing tests** (names fixed; keys and `Action`s unchanged): `wifi_bluetooth_and_dnd_rows_lead_with_a_moving_glyph_and_no_trailing_switch`, `airplane_and_vpn_rows_end_with_a_check_capsule`, `a_held_row_takes_no_click_and_no_focus_and_dims_its_glyph`, `the_glyph_on_off_follows_the_state_and_animates_on_a_change`, `a_click_on_the_row_toggles_as_before`, `the_old_switch_knob_key_is_gone`.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Rewrite `row_view` (`island/pages/rows.rs` about line 361) to draw `icon_toggle_glyph(row_key, glyph_key, glyph, on, icon::MD, cx)` where the static glyph was, and `check_capsule_mark(row_key, …)` for `Trailing::Capsule`; keep the row interactive with `Plate::Row`. Do-Not-Disturb (`notifications.rs:253` and `island/menu.rs:151`) uses `ToggleGlyph::Bell` with "on" = quiet. Delete `view::switch` and fix every caller; update the existing tests that read `switch-knob`.
- [ ] **Step 4:** `cargo test -p celestina --locked -j 3`. Expected: PASS.
- [ ] **Step 5:** One nest capture (recipe in `niri-melibea-nested-testing`) of the network and notifications pages, scale 1 and 1.5, beside the preview's section 1 column V2; record differences in the evidence.

## Unit SC3 — Level panel

**Files:** `celestina/src/osd/popup.rs` (`level_slider` line 344, `mute_row` line 317), `osd/audio_rows.rs` (`stream_row` line 396), `osd/monitor_rows.rs` (`monitor_row` line 252), `osd/surface.rs` (input), `island/sheets.rs`.

**Interfaces:**
- Consumes: SC1's `ControlSurface`, `controls::{slider, slider_mute_key, SliderSpec, SliderGlyph}`.
- Produces: `popup::level_slider(control, percent: Option<u8>, muted: Option<bool>, glyph: Option<SliderGlyph>, cx: &ViewCx<'_>) -> View`; the node key stays `slider_key(control)`; the glyph's key is `slider_mute_key(&slider_key(control))`, and `popup::Control`/its `mute` mapping answers it where `level-mute-switch` was answered.

### Task 1: The surface owns a `ControlSurface`

- [ ] **Step 1: Failing tests** in `osd/` : `a_level_sheet_view_is_built_over_a_view_cx`, `the_sheet_asks_for_frames_while_the_slider_grows_under_the_pointer`.
- [ ] **Step 2:** Run `cargo test -p celestina --locked osd -j 3`. Expected: FAIL.
- [ ] **Step 3:** Hold a `ControlSurface` for the sheet's tree; route the pointer and keys through its `pointer`/`key` before the tree's own handling, as the window host does.
- [ ] **Step 4:** Same command. Expected: PASS.

### Task 2: Sliders with the mute glyph

- [ ] **Step 1: Failing tests:** `the_output_slider_has_the_volume_glyph_and_the_input_slider_the_microphone`, `brightness_has_a_slider_with_no_glyph`, `a_click_on_the_glyph_asks_to_mute_and_moves_no_level` (events map to the same worker commands the old switch sent), `a_drag_past_either_end_pins_zero_or_max`, `arrow_keys_step_by_the_popups_step`, `a_muted_slider_keeps_its_level_and_turns_grey`, `a_slider_with_no_reading_is_disabled_and_takes_no_input`, `the_mute_row_and_the_stream_mute_button_are_gone`, `a_stream_slider_keeps_its_fill_at_least_the_glyph_wide`.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Replace `level_slider` and the `Slider::new` call; delete `mute_row` and the stream's round mute button; map `slider_mute_key` clicks to the existing mute commands; recompute `slider_h`, `compact_h`, `body_size` and `list_h` (`audio_rows.rs` about lines 192 to 204) from the control's token heights (28, 34), not from the old handle size.
- [ ] **Step 4:** `cargo test -p celestina --locked -j 3`. Expected: PASS.
- [ ] **Step 5:** One nest capture of the volume sheet at scale 1 and 1.5 beside the preview's section 2.

## Unit SC4 — Buttons

**Files:** `celestina/src/island/view.rs` (`button`, `button_filled`, `back_control`), `island/pages/steps.rs` (`connect`, `cancel`, `button_text`), `island/pages/clipboard.rs:406`, `island/pages/notifications.rs:299`, `island/pages/place.rs`, `notifications/banners.rs:506`, `polkit/view.rs:328,336`, `storage/view.rs:313`, `island/pages/rows.rs:484` (rescan).

**Interfaces:**
- Consumes: `controls::{button, ButtonKind, icon_button}`.
- Produces: `view::button(key, label, kind: ButtonKind, enabled: bool, cx: &ViewCx<'_>) -> View` replaces both `button` and `button_filled`; `BUTTON_H` is removed (the token `control::CAPSULE_BUTTON_HEIGHT` rules); one `Main` per surface is the page's rule, not enforced.

- [ ] **Step 1: Failing tests:** `buttons_have_the_token_height_at_text_scales_1_0_and_1_3`, `connect_is_a_main_button_disabled_until_ready`, `cancel_is_text_only`, `a_dangerous_action_uses_the_destructive_kind`, `back_eject_and_rescan_are_32_px_circles_with_a_plate_only_under_the_pointer`, `an_ejecting_device_shows_a_disabled_eject_and_a_spinner`, `every_button_keeps_its_key_and_its_action`.
- [ ] **Step 2:** Run `cargo test -p celestina --locked -j 3`. Expected: FAIL.
- [ ] **Step 3:** Swap each construction site; where a button sat in a row of fixed height (steps footer, banner actions) re-derive the row from the token. Banner action roles (`action_roles`, `banners.rs:96`) map to `ButtonKind` (accent → `Main`, danger → `Destructive`, rest → `Normal`).
- [ ] **Step 4:** Same command. Expected: PASS. One nest capture of the connection step, a banner and the storage page at scale 1 and 1.5, beside the preview's section 3.

## Unit SC5 — Fields (security)

**Files:** `celestina/src/island/pages/steps.rs` (`pill` 666, `secret_field` 680, `name_field` about 694), `island/step_state.rs`, `polkit/view.rs:215`, `keyring/view.rs:282`.

**Interfaces:**
- Consumes: `controls::secret_text_field_of(key, state, placeholder, error, cx)` (SC1), `controls::text_field`.
- Produces: the three prompts draw the 34 px box with the 2 px line; the secret handling, the node keys (`field_key(n)`), the wipe on focus loss and every `SecretFieldState` use stay as they are.

- [ ] **Step 1: Failing tests:** `the_password_field_is_a_34_px_box_with_dots_and_a_focus_line`, `an_error_keeps_the_line_in_danger_and_shows_its_message_below`, `focus_loss_wipes_the_secret_and_the_dots_vanish`, `a_paste_ctrl_c_ctrl_x_ctrl_a_and_input_method_text_do_nothing_and_wipe_the_text`, `enter_on_an_empty_secret_submits_nothing`, `the_polkit_and_keyring_prompts_keep_their_field_keys`, `no_secret_is_printed_by_the_views_debug_output`.
- [ ] **Step 2:** Run `cargo test -p celestina --locked -j 3`. Expected: FAIL.
- [ ] **Step 3:** Swap the pills for `secret_text_field_of` and `text_field` (name field); do not touch `SecretField`, `Secret` or the key path. Search pills stay.
- [ ] **Step 4:** Same command. Expected: PASS. One nest capture of the connection step and the polkit prompt (fake agent) at scale 1 and 1.5. Three review rounds (security).

## Unit SC6 — Bar glyph motion

**Files:** `celestina/src/pieces/{volume,level,network,bluetooth,notifications}.rs`, `bar/view.rs`.

**Interfaces:**
- Consumes: `icon_toggle_glyph(lit_of, key, glyph, on, icon::SM, cx)`; a `ControlSurface` held by the bar tree owner (`island/bar_tree.rs`).
- Produces: pieces whose glyph has a designed motion (volume muted via `ToggleGlyph` extension below, Wi-Fi, Bluetooth, bell/DND) draw it moving; the piece's shape, plate and text stay. The volume piece needs a speaker glyph: add `ToggleGlyph::Speaker` and `Microphone` (the preview's `k-vol`, `k-mic`) to `controls/toggle.rs` in this unit, with tests `the_speaker_folds_its_waves_then_draws_the_cross`, `the_microphone_dims_and_is_struck`.

- [ ] **Step 1: Failing tests:** `a_piece_glyph_changes_with_motion_and_the_bar_stops_animating_after_it`, `reduced_motion_changes_the_glyph_at_once`, `the_piece_keeps_its_size_plate_and_text`, `a_piece_whose_glyph_has_no_motion_is_untouched` (battery, brightness, power profile).
- [ ] **Step 2:** Run `cargo test -p celestina --locked -j 3`. Expected: FAIL.
- [ ] **Step 3:** Implement; the bar's `is_animating` (`island/bar_tree.rs`) includes the surface.
- [ ] **Step 4:** Same command. Expected: PASS. One nest capture frame sequence of one toggle.

## Models (a heuristic estimate, for the author to approve)

| Unit · chunk | Model | Reasoning | Why |
|---|---|---|---|
| SC0 · documents | Sonnet 5.5 | medium | an ADR and three rows, ledger rules |
| SC1.1 · `ControlSurface`, host delegation | Opus 5.5 | high | the API the shell builds on; extracts input code from the host without changing it |
| SC1.2 · display variants, bell, secret over a state | Sonnet 5.5 | medium | given signatures, a preview to match |
| SC1.3 · dependency | Sonnet 5.5 | medium | a manifest line and checks |
| SC1.R · final review | Fable 5.2 | high | different from the implementer; sets the API |
| SC2.1 · seam in the Island | Opus 5.5 | high | many trees, frame requests, input routing |
| SC2.2 · rows | Sonnet 5.5 | medium | given tests, a repeated pattern |
| SC3.1–SC3.2 · level panel | Opus 5.5 | high | input path of a separate surface, sizes derived from tokens |
| SC4 · buttons | Sonnet 5.5 | medium | many mechanical call sites, named tests |
| SC5 · fields | Opus 5.5 | high | password handling and wipe rules |
| SC6.1 · speaker and microphone glyphs | Opus 5.5 | medium | new motion built to a preview |
| SC6.2 · bar wiring | Sonnet 5.5 | medium | follows SC2's pattern |
| SC2.R–SC6.R · final reviews | Fable 5.2 | high | different from implementers; SC5 gets a third round |

## Execution sessions

Each is a fresh session opened from a card the author confirms, named as below, brief pointing here; chunks run as subagents; the session reads every diff.

| Session | Units | Starts when |
|---|---|---|
| `SC0 · ADR 0016 y documentos` | SC0 | the author approves this plan |
| `SC1 · ControlSurface y puente` | SC1 | SC0 landed; a compile slot free; Cuprita's session informed of the files it touches |
| `SC2 · interruptores de la Isla` then `SC3`, `SC4`, `SC5` stacked | SC2 to SC5 | SC1 landed |
| `SC6 · movimiento de glifos en la barra` | SC6 | SC1 landed; a compile slot free |

## Left open

- The glyph's own 10 % plate (decision 2) and a sun glyph for brightness (decision 4) wait on the author.
- Validation rows (`VAL-CEL-I-…`) are added by each unit as pending; the author validates on screen.
- Not done here: notification dismiss, launcher clear button, transport buttons, the update button, tabs, chips, search pills.
