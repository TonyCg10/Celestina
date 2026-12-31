# Focus list, Glance, finder, tab preview, image sizes (BER-22) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development or executing-plans. Checkboxes track progress.

**Goal:** Fill from the focused field, and four navigation improvements, in one landing.
**Architecture:** `berilo/ui` becomes a package; bridge and vault rules in their own packages; new views in
`berilo/web`; `berilo/src/window` only wires.
**Spec:** `2026-12-29-berilo-navigation-design.md` (read it whole). Copy sizes from the preview's `gen.py`, `gen2.py`.

## Delivery

| Delivery | Chunks | Landings |
|---|---|---|
| BER-22 | T1–T8, commits on `unit/suite/BER-22` | One, at the end |

Order: T1 → T2 → T3 → T4; T5 → T6; T7 and T8 any time after T1. One worktree, so one writer at a time.

| Chunk | Model (heuristic) | Reasoning | Reason |
|---|---|---|---|
| T1 `berilo-ui` package | Sonnet 5.6 | medium | Mechanical move, compiler-checked |
| T2 bridge, page script, guard | Opus 5.6 | medium | Sensitive; hostile input |
| T3 vault list model | Opus 5.6 | medium | Sensitive; secrets and rechecks |
| T4 list view and window wiring | Opus 5.6 | medium | BER-19's defects were all here |
| T5 Glance | Sonnet 5.6 | medium | Views and one gesture |
| T6 finder | Sonnet 5.6 | medium | Reuses the address state |
| T7 tab preview | Sonnet 5.6 | high | GPU lifetime order; privacy rules |
| T8 image sizes, docs | Sonnet 5.6 | medium | Small and closed |
| Final review | Fable 5.2 | high | Neither implementer; critical security, which the author allowed |

## Global Constraints

- Base: `main` if BER-21 is there (`git log origin/main --grep BER-21`), else
  `scripts/worktree.sh open suite BER-22 --from unit/suite/BER-21` and land BER-21 first. On 2026-12-29 it was not:
  tip `9964a76d0`, and `main` had moved to `1e0c9b64d`.
- Check BER-22 is still free in `docs/plans/active/2026-11-25-cel-tracks-docs.md`; declare its row before code.
- First commit: spec and plan into `docs/superpowers/{specs,plans}/2026-12-29-berilo-navigation-{design,plan}.md`.
- Chunk proof, from the worktree, `CARGO_BUILD_JOBS=3`:
  `cargo check --manifest-path berilo/Cargo.toml -p <crate>`, `cargo test --manifest-path berilo/Cargo.toml -p <crate> <filter>`.
  No clippy, battery, CEF harness, smoke or nest in a chunk.
- Never run Berilo or `rbw`; tests use the fakes. No new external dependency. No change in `celestina/crates/**`.
- Cap 20 000 lines a crate, tests included (`python3 scripts/check-crate-size.py`). On 2026-12-29: `berilo`
  19 874, `celestina-app` 19 783, `celestina-ui` 19 004.
- Sensitive (`berilo/AGENTS.md`): `engine`, `guard`, `bridge`, `vault-io`, `packages`, `prompts`.
- Product copy in `berilo/copy` as the spec quotes it. Code, tests and docs in English. Every new file starts
  with a header comment. Colours, radii and type by theme role (`scripts/check-style-literals.py`).
- **Window tests go through the real order**: motion, press and release or key into
  `window_event_here`/`grab_key`, then a drawn frame; as `the_key_opens_the_menu_wherever_the_window_is`. A test
  that calls the handler directly does not count for wiring.

## Review Focus

1. No path fills without a native click or key on an armed list; page messages in any order, rate or size.
2. Focus reported by one frame, choice after another frame or document took its place.
3. Two windows: the list, its keys, its share state and its wipe belong to one window.
4. Names, users and codes gone after every close in the spec; nothing in logs or `Debug`.
5. Frames: none of a document with a password or code field, also when the field appears after the tab was
   last captured; texture released once, never drawn after release.
6. Blur while a video plays in the glance: if it cannot hold the frame rate, say it; do not lower the design
   silently.
7. Enter, arrows, `+` and `−` reach the page whenever Berilo has no use for them.

## File Structure

| File | Responsibility |
|---|---|
| Move `berilo/src/ui/**` → `berilo/ui/src/**` | Package `berilo-ui` (≈13 100 lines; `berilo` stays ≈6 800) |
| Create `berilo/src/window/bench.rs` | The fake engine, `Win`, `Bench` of `vault_tests.rs`, shared |
| Modify `berilo/engine/src/bridge.rs`, `cef/{bridge_cef,page_script}.rs` | Messages, field reports, `fill-user`, viewer relay |
| Modify `berilo/bridge/src/lib.rs`, `berilo/guard/src/lib.rs` | Input rule, outcomes, `field_target`, `private_page` |
| Create `berilo/vault-io/src/focus.rs` | The list's model |
| Modify `berilo/vault-io/src/{control,worker,fill}.rs` | Its jobs, routing, user-only fill |
| Create `berilo/web/src/{focus_list,behind,finder,tab_preview}.rs` | Views and placement |
| Create `berilo/src/window/{focus_list,finder,tab_preview}.rs` and `*_tests.rs` | Wiring |
| Modify `berilo/web/src/glance.rs`, `berilo/src/window/glance.rs` | G2 |
| Modify `berilo/settings`, `settings-ui/src/keys.rs`, `copy`, `packages`, `paquetes/ampliador/ampliador.js` | Settings, copy, sizes |

## T1: `berilo-ui` package

Facts: `src/ui` uses `crate::` only for packages `src/lib.rs` re-exports, plus `window::{MIN_SIZE, page_key}`
(tests only). No `impl Ui` outside `src/ui`. 143 items are `pub(crate)` or `pub(super)`.

- [ ] `berilo/ui/Cargo.toml` as `web/Cargo.toml` (`test-support` in dev-dependencies). `ui/src/lib.rs` = today's
  `ui/mod.rs` plus the same re-exports (`copy`, `prefs`, `prefs_ui`, `web`, `downloads`, `dark`, `prompts`,
  `guard`, `vault`…) so paths do not change. Move `MIN_SIZE` and `page_key` there; `window.rs` re-exports both.
- [ ] `berilo/src/lib.rs`: `pub use berilo_ui as ui;`. Raise to `pub` only what `src/window*` uses.
- [ ] Add `ui` to `berilo/Cargo.toml` (member, dependency) and `berilo/ui` to `source_roots` and
  `production_inputs` in `docs/projects.toml`. `bash scripts/check-architecture-contract.sh`: any allowlist that
  names a `berilo/src/ui` path follows the move.
- [ ] Move the fakes and `Bench` to `window/bench.rs`; `vault_tests.rs` keeps its tests. `Fake` gains
  `sent: Vec<(ViewId, Option<String>, String, String)>` from `bridge_send` and `inputs: Vec<InputEvent>` from `send`.
- [ ] `cargo test -p berilo-ui`; `cargo test -p berilo window::vault_tests`; `check-crate-size.py`. No behaviour
  change. Commit as a pure move.

## T2: bridge, page script, guard

**Interfaces produced:**
- `BridgeMessage::Field { kind: FieldKind, sure: bool, rect: FieldRect }`, `FieldGone`, `Viewer(ViewerState)`;
  `enum FieldKind { Login, User, Code }`; `struct FieldRect { x, y, w, h: f32 }` built only by
  `FieldRect::clamped(x, y, w, h: f64) -> Option<Self>`; `enum ViewerState { Ask, Open, Closed }`.
  `MAX_ARGS` 4 → 6.
- `berilo_bridge::Outcome::{Field { kind, sure, rect, frame: FrameRef }, FieldGone { frame }, Viewer { state, frame }}`;
  `FIELD_INPUT: Duration = 1 s`. `Field` is `Nothing` without real input after the commit and within `FIELD_INPUT`, or
  when that input already opened a list.
- `Guard::field_target(&self, view, frame: &FrameRef, devtools: bool) -> Option<fill::Target>`;
  `Guard::private_page(&self, view) -> bool` (password or code field reported, fill sent or certificate
  exception, since the last commit of the top document); `Guard::filled(&mut self, view)`.

Script: `focusin` and `click` on an input, trusted events only (`e.isTrusted`), kinds and `sure` as the spec;
`focusout`, removal, `scroll`, `resize` → `field-gone`. Rect = `getBoundingClientRect` plus the offsets of
`frameElement` up to the top, divided by the top `innerWidth`/`innerHeight`; an exception on the way → no report.
Fractions make zoom and scale irrelevant. `receive`: `fill-user` sets only the focused or first user field.
A page with only a code field also counts for `private_page`: report it like `form`, without lighting the key.

- [ ] Tests first. `engine` `bridge::tests`: `field_arity_and_kinds_are_exact`, `a_rect_is_clamped_or_dropped` (NaN,
  infinite, negative, huge). `bridge`: `a_field_without_input_opens_nothing`,
  `input_before_the_commit_does_not_count`, `one_input_opens_one_list`, `a_field_gets_no_reply`; extend
  `bridge_never_returns_secrets`. `guard`: `the_target_is_the_reporting_frame`,
  `a_fill_or_password_field_makes_the_page_private_until_it_commits`.
- [ ] CEF harness cases in `engine/tests/cef_harness.rs`, written now, run in the battery:
  `focus_reports_the_field_once_clicked`, `autofocus_is_ignored`, `same_origin_frame_adds_its_offset`,
  `cross_origin_frame_reports_no_field`, `user_only_fill_never_touches_a_password_field`.
- [ ] Implement, pass, commit.

## T3: the list's model

**Interfaces produced** (`berilo_vault_io::focus`), pure:
- `struct FocusList`, held as `Control::focus: Option<FocusList>`.
- `Control::field(&mut self, req: FieldRequest, now: Instant) -> Vec<Out>`,
  `FieldRequest { view: ViewId, kind: FieldKind, sure: bool, target: Target }`.
- `Control::focus_key(&mut self, key: FocusKey, now_target: Option<Target>, now) -> (bool, Vec<Out>)`: `true` =
  taken; `enum FocusKey { Up, Down, Enter, Escape, Other }`.
- `Control::focus_click(&mut self, click: FocusClick, now_target: Option<Target>, now) -> Vec<Out>`;
  `enum FocusClick { Row(usize), Unlock, Search }`.
- `Control::focus_moved(&mut self, now)` re-arms; `Control::close_focus(&mut self)` wipes.
- `FocusList::shown(&self, now) -> FocusShown { host, selected: Option<usize>, page: FocusPage }`;
  `enum FocusPage { Loading, Accounts(Vec<RowShown>), Confirm(Text), Locked { own: bool }, Empty, Codes(Vec<CodeRow>), Sharing }`;
  `CodeRow { name: Text, code: Option<Text>, left: u64 }`.
- `Job::Focus { token: u32, ask: FocusAsk }`, `Done::Focus { token, result }`; `enum FocusAsk { List, Codes(Vec<String>) }`.
  The worker runs `Codes` with an empty nonce (the pinentry refuses it: `pinentry/src/main.rs::allowed`):
  `ItemMeta`, then `ItemGet(id, Field::Totp)` where `fields` has `totp`. At most 3 ids.

Rules: unsure kinds and `Loading` draw nothing until there is a match; status `Unknown` asks `Job::Status` first; a
`token` that is not the live one is wiped and ignored; matching is `matching::offered` under `rules.matching`;
filter on arrival and zeroize the rest as `Menu::drop_items`. The choice reuses `Seen`, `VaultConfirm`,
`fill::{check, recheck}` and `Job::{Password, Code}`; the user name for the answer is kept in the list, not
taken from `menu`. `FieldKind::User` sends `Out::Send { kind: "fill-user", payload: {"user"} }` without a job
and saves no pair. `"Desbloquear"` starts what `MenuClick`'s unlock starts, then loads if the list still
lives and its target is unchanged. `set_sharing`, `lock_now`, `signalled` and `toggle` close or switch it.

- [ ] Tests: `nothing_is_sent_without_a_choice` (every message and answer order), `a_choice_waits_500_ms`,
  `rows_and_confirm_rearm`, `enter_needs_a_selected_row`, `typing_closes_and_passes_the_key`,
  `the_first_fill_line_also_holds_here`, `a_user_field_reads_no_password_and_saves_no_pair`,
  `a_navigated_frame_gets_nothing`, `a_late_answer_is_dropped`, `sharing_reads_no_name`,
  `an_unsure_field_without_accounts_shows_nothing`, `a_reprompt_code_shows_no_digits`, `every_close_wipes`,
  `the_menu_and_the_list_do_not_mix_answers`. Implement, pass, commit.

## T4: list view, wiring, setting

**Consumes** T2, T3. **Produces:** `focus_list::place(rect: FieldRect, page: (f32, f32), height: f32) -> (f32, f32)`,
`focus_list::view(&FocusShown, at, &Icons, &ViewCx) -> View`, `k_card()`, `clicked(Key) -> Option<FocusClick>`.

- Card is a child of the page area, above the page and below sheets; `kit::floating_card`, which takes the
  pointer. Fallback icon: the letter tile. Rows ≥ 48 px, role and name for each, selection announced.
- `grab_key`: after full screen and Glance, before `record_key`: `Browser::focus_list_key`. Only with the page
  focused and that window's list.
- `area_input_here`: a press or wheel on the page closes the list before it passes on; the press of an unarmed
  card is swallowed by the card. `dismissable`/`pressed_outside` for the rest of the window.
- `tick`: countdown each second, arming deadline. Close on every item of the spec's list; put the closes in one
  function called from tab switch, window deactivation, navigation, resize and zoom.
- `vault_on_focus` in `settings/src/{lib,registry}.rs` and `copy`; off closes a live list.

- [ ] View tests: `the_card_stays_inside_the_page` (corners, narrow, tiny page), `each_state_lays_out`.
- [ ] `window/focus_list_tests.rs`, real order, for `SidebarMode::{Full, Rail}`:
  `click_on_a_row_fills_once_after_arming` (checks `Fake.sent`), `a_click_before_arming_reaches_nobody`,
  `arrow_enter_fills_and_the_page_never_sees_them`, `enter_without_an_arrow_reaches_the_page`,
  `escape_closes_and_a_second_escape_reaches_the_page`, `a_page_press_closes_and_reaches_the_page`,
  `a_tab_switch_closes`, `the_other_window_keeps_its_keys`, `search_opens_the_menu`, `locked_row_unlocks_and_lists`,
  `no_list_under_a_sheet_or_a_glance_scrim`.
- [ ] Amend the threat model: 6.1 table and "Berilo to page", 7.5, 7.6, 7.7, as the spec's section 1. Commit.

## T5: Glance G2

**Produces:** `behind::view(page: View, at: f32, size: (f32, f32), cx: &ViewCx) -> View` (`at` 0–1: blur 10, scale
.95, radius 20, dim .45), used by T6; `glance::card_rect(page: (f32, f32)) -> Rect`.

- `page_of`: today the glance is a child of the raw page area. Wrap only picture, popup, veil and load line in
  `behind`; card, column and pill are siblings above. Home and settings go through the same wrapper.
- `card_rect` replaces `SIDE`, `TOP`, `BOTTOM` in `in_page`, `page_around`, view size and input; one source.
  Side margin `clamp(64, .13 × width, 190)`.
- `gesture()`: remove the Alt+Enter branch. Alt+left press not on a link, with a non-empty selection →
  `Gesture::Search`; take its release too. A link wins. Page menu row and bar's Alt+Enter unchanged.

- [ ] Rewrite `alt_enter_searches_the_selection_and_else_reaches_the_page` as
  `alt_click_searches_the_selection_and_else_reaches_the_page`; geometry tests at 1440×852, 640×420 and
  2560×1440: centred, buttons inside the page, pill on the edge. Add `alt_enter_reaches_the_page`,
  `the_blurred_page_holds_no_card`, `reduced_motion_lands_at_once`; window test for press, release and the
  buttons by pointer. Implement, pass, commit.

## T6: finder

**Produces:** `enum AddressPlace { Bar, Home, Finder }` in place of `Address::in_page`; `Ui::toggle_finder(&mut self,
&Profile) -> Vec<Effect>`; `Effect::OpenTab(String)` handled by `open_url_tab`; `finder::view(...)`.

- `finish_pick`: `Pick::Navigate` in `Finder` → `OpenTab`; Alt → `OpenGlance`; `Switch` unchanged. With no text and no
  row, Enter does nothing. Empty: first 5 of `Ui::sites`, also when `home_sites` is off (own call to `home::pick`).
- `ShortcutId::Finder` (`ALL` 14, factory `('k', ctrl)`), `Shortcut::Finder` with the free id 43,
  `row!(2, key "key_finder" Finder)`. A profile whose own shortcut already uses Ctrl+K keeps it: the finder then has none.
- Double click: `k_tab_wheel` catcher gets `ButtonMask::LEFT`, press with `clicks == 2` → `toggle_finder`. Same catcher
  behind `sidebar.rs::empty_space`. Rows are above it and keep their own clicks.

- [ ] Tests: `ctrl_k_opens_over_page_home_and_settings`, `enter_opens_a_tab_alt_enter_a_glance`,
  `an_open_tab_is_switched_to`, `escape_and_outside_close`, `a_taken_ctrl_k_is_kept`,
  `the_bar_closes_when_the_finder_opens`; by pointer, `Full`, `Rail`, empty and full spaces:
  `double_click_on_the_gap_opens_it`, `one_click_or_a_row_does_not`. Implement, pass, commit.

## T7: tab preview

**Produces:** `tab_preview::Frames`: `put(TabId, Zeroizing<Vec<u8>>)`, `get(TabId)`, `drop_tab(TabId)`, `clear()`; `MAX = 40`,
`SIZE = (576, 360)`. `tab_preview::view(title, host, asleep, Option<ImageHandle>, at, &ViewCx) -> View`.

- Capture: `video_here` releases pictures of views no longer shown. Move those of a tab leaving the front to
  `leaving: Vec<(TabId, ViewId, Adopted)>`; `images()` draws each with `ImageCx::render_offscreen(SIZE, …)` (cover, top
  aligned), stores it and releases the picture. `images` comes after `video` with GL current. A failure means no
  frame. No `unsafe`, no engine change.
- Sleep right after the switch must not lose it: a view in `leaving` closes after its frame; check
  `Lifecycle`'s order, and drop the entry when `Fake`/engine no longer has the texture.
- `Guard::private_page(view)` at capture → no frame; a page turning private or a new site → `drop_tab`.
  Clear on `Message::VaultLock`'s session signal, setting off and profile closed.
- Hover: `UiEvent::Pointer(k_tab | k_pin, Enter | Leave)` with `label_clock::LABEL_DELAY`; one upload on show, release on
  hide. Rail tiles drop `.label` while the setting is on and keep their accessible name.

- [ ] Tests: `forty_frames_then_the_oldest_goes`, `a_private_page_leaves_no_frame_and_drops_the_old`,
  `lock_and_setting_off_clear`, `sharing_hides_the_picture`, `the_card_stays_inside_the_window`; window, by pointer:
  `hover_shows_after_the_delay_and_leave_hides`, `a_sleeping_tab_says_so`, `a_press_or_drag_hides_it`,
  `each_picture_is_released_once` (Fake with pictures). `render_offscreen` needs a GPU: skip without one, and say it.
- [ ] Note the readback time from one test run in the evidence. Implement, pass, commit.

## T8: image sizes, documents

**Produces:** `enum ImageZoomSize { Small, Medium, Large }` with `step(self, up: bool) -> Self`;
`Browser::viewer: Option<(ViewId, FrameRef)>`; `Browser::viewer_key(keysym, held) -> bool`.

- `ampliador.js`: `CustomEvent("berilo-viewer", { detail: "ask" | "open" | "closed" })` on `document`; the page script
  relays it as `viewer`. `receive("viewer-size")` dispatches `berilo-viewer-size`. Ask when the pointer enters a
  candidate, 300 ms before showing. Max 35/50/70 `vw`/`vh`. Badge copy: head line `language-contract: product-copy`.
- `viewer_key`: `+`, `=`, `−` and the keypad's, no Ctrl/Alt/Logo, front view, `Open`; saves through the settings flow and
  sends the size. A navigation, tab switch, `Closed` or `image_zoom` off forgets the viewer. Held keys: one step a press.

- [ ] Tests: `plus_changes_the_size_and_saves_it`, `ends_of_the_scale_stay`, `without_a_viewer_the_key_reaches_the_page`,
  `ctrl_plus_is_still_the_zoom`, `a_viewer_message_changes_no_setting`, `image_zoom_off_ignores_it`.
- [ ] Threat model 6.1 rows; design document's shortcut list; `berilo/VALIDATION.md` rows VAL-BER-22-1..8 (list, two-step login,
  code, sharing, Glance, finder, preview, sizes); `STATUS.md`. Commit.

## Close

- [ ] `cargo fmt`; `python3 scripts/session-checks.py berilo` once (CEF harness included);
  `bash scripts/check-architecture-contract.sh`; `python3 scripts/check-crate-size.py`. A second run only after a fix.
- [ ] `/simplify` in the session, no subagents; `stop-slop` on documents.
- [ ] Evidence `docs/evidence/<date>-ber-22.md`: models, battery runs, rounds, what was not seen on screen, blur cost.
  Inventory `docs/inventories/2026-11-25-cel-tracks-docs/BER-22.numstat.tsv` as `docs/standards/verification.md` says.
- [ ] Final review `/code-review` with this plan's Review Focus; at most 3 rounds.
- [ ] Give the author the `land-unit.py` command (a `suite:` unit, `--kind maintenance`, imperative `--summary`); tier critical.
  No smoke, no nest.
