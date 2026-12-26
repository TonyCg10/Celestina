# CEL-I-071 · The portal's access dialog in the shell — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development. Steps use
> `- [ ]`. Read the root `AGENTS.md`, `celestina/AGENTS.md`, `docs/standards/verification.md`, the
> spec, and the polkit design (`docs/superpowers/specs/2026-10-17-celestina-polkit-agent-design.md`
> §5–§6) first. **Large unit, security path: its own session, up to three review rounds with another
> model.** No per-chunk reviewer: the session reads each diff; the final review is the gate.
> Chunk subagents do not land: they read neither `docs/contracts/landing.md` nor the ledger, and
> write no plans.

**Goal:** the shell serves `org.freedesktop.impl.portal.Access` and asks for portal permissions
(camera, screenshot, location, wallpaper, the rest) with the polkit card's family, Spanish copy of its
own, the app's real id, and no way for a client to grant in the person's place.

**Architecture:** pure request model in `celestina_shell::access` (app id, trusted name, kind,
choices, answers, gate). A session-bus worker `src/providers/access/` owns
`org.freedesktop.impl.portal.desktop.celestina-shell`, obeys only the owner of
`org.freedesktop.portal.Desktop`, holds each call's header and answers later. The loop's
`src/access/` maps the card exactly as `src/keyring/` maps its own (proof, guard, lock, the other
prompts). Duty `access`, off by default.

**Tech stack:** Rust; zbus 5 blocking API, no object server (as `src/providers/keyring/bus.rs`);
`celestina-ui`, `celestina-paint`, `celestina-app::controls` (`button`, `check_capsule`,
`segmented`); `celestina_core::desktop_entry`. No new crate.

**Spec:** `docs/superpowers/specs/2026-12-25-celestina-portal-access-design.md`. **Approved
preview:** variant A, 2026-12-25, `/home/toni/CODIGO/previews/2026-12-25-portal-access/index.html`
(§1 comparison with gtk, §3 the nine states, §4 copy table, §5 rules).

## Global Constraints

- Size **large**, security path (touches `celestina/src/polkit`, adds a consent UI). Landing tier
  **critical**; it waits for the blocking smoke phases (`celestina/AGENTS.md`). Kind `maintenance` (a `suite:` row bumps no version).
  Review up to **three** rounds, another model.
- Session: `scripts/worktree.sh open celestina CEL-I-071`; declare the ledger row in
  `celestina/docs/plans/active/2026-11-25-cel-tracks.md` (status `in progress`) first; commits on
  the branch use `celestina-maintenance:`; land with `python3 scripts/land-unit.py
  unit/celestina/CEL-I-071 --kind maintenance` from the canonical checkout **only on the author's word**.
- Compile: chunks `cd celestina && cargo check -p <crate>` and `cargo test --locked -p <crate>
  <filter>` only (`cargo test --locked -p celestina-shell access::`, `cargo test --locked -p celestina
  access`). With every chunk done: `cargo fmt`, then `python3 scripts/session-checks.py celestina`
  once, and `bash scripts/check-architecture-contract.sh`. `CARGO_BUILD_JOBS=3`.
- Test safety: never run `celestina` against the live session; never own
  `org.freedesktop.impl.portal.desktop.celestina-shell` on the real bus; never touch
  `~/.config/xdg-desktop-portal/`, `~/.local/share/xdg-desktop-portal/` or the real PermissionStore.
  Bus tests use `crate::tray::test_bus::PrivateBus`.
- Copy: Spanish only in `src/copy.rs`, exactly the spec's §4.4 table; repository text English;
  dark scheme only.
- `unsafe` forbidden; no production `unwrap`/`expect`/`panic!`; bus input hostile and bounded;
  never log the app's strings at `info` or above.
- Never install the `.portal` or edit `portals.conf` in the session: that is the author's step
  after VAL (spec §4.8).

## Decisions taken in this plan (for the author to check)

1. **Share the leaves, not the states.** Reused as they are: `PromptClock`, `PromptHost`
   (`prompt_elsewhere`), `polkit::state::{Ctx, InputOutcome, MAP_TIMEOUT}`, `polkit::view::{CARD_W,
   GLYPH_SIZE, dim}`, `DumpableWindow::process()`, `display_text::sanitise_display`,
   `bus_signal::name_owner_change`, the keyring worker's reader pattern. `AccessState` is its own
   type, as `KeyringState` is (one request, no secret, a deferred reply).
2. **Three prompts never hold the keyboard together.** `App::prompt_claims_keyboard` covers
   polkit, keyring and access; each host's `prompt_elsewhere` is true while either other one claims.
3. **A request that cannot be shown is an error, never a "no"** (spec F4, §4.6).
4. **Non-modal keeps the exclusive keyboard and its proof**; it only drops the scrim and uses a
   `Centred` surface sized to the card (preview §3, "Captura una vez").
5. **The rollback is the author's** (spec §4.8); the shell ships the `.portal` file in
   `celestina/contrib/xdg-desktop-portal/` and installs nothing.
6. **Sensitive paths grow**: `celestina/src/access`, `celestina/src/providers/access`,
   `celestina-rs/crates/celestina-shell/src/access.rs` and `src/access/` beside it,
   `celestina/tests/access_*.rs` join `docs/standards/verification.md` "Sensitive paths" and
   `scripts/landing-tiers.toml` `sensitive`.

## Question only the author can answer

- **Q1 — duty default.** Off when absent until `VAL-CEL-I-071` passes (as `keyring`), or on? This
  plan: off. (Either way nothing changes until the `.portal` and `portals.conf` line are installed.)

## Review Focus

1. **A caller that is not xdp** (another process, xdp restarted under a new unique name, a forged
   `NameOwnerChanged`): `AccessDenied`, no card; a new owner ends the old owner's requests. Tests:
   chunk 2 `a_stranger_gets_access_denied_and_no_card`, `a_forged_owner_change_is_ignored`,
   `a_new_portal_owner_ends_the_old_requests`.
2. **A stored "no" nobody gave**: every non-person ending replies an error. Tests: chunk 1
   `only_a_person_answers_with_a_response_code`; chunk 3 `an_unproven_keyboard_replies_an_error`,
   `idle_replies_an_error`, `a_card_up_at_lock_is_retired_with_an_error`; chunk 2
   `close_from_the_portal_replies_an_error_and_returns_unit`.
3. **A spoofed name**: a `.desktop` in a user-writable place, a symlink out of the trusted tree, a
   world-writable directory. Tests: chunk 1 `a_user_owned_desktop_file_gives_no_name`,
   `a_symlink_into_home_gives_no_name`, `a_group_writable_directory_gives_no_name`,
   `the_title_never_carries_the_incoming_text`.
4. **A press that was not the person's**: Enter held before the card, a click inside the guard, a
   pointer resting on "Permitir" when the card appears. Tests: chunk 3
   `keys_pressed_before_the_enter_are_dropped`, `nothing_grants_inside_the_guard`,
   `a_pointer_already_on_grant_must_leave_and_come_back`, `enter_on_deny_focus_denies`.
5. **Hostile options**: 10 000 choices, a 1 MB label, a wrong variant type, a non-request handle, a
   duplicate handle. Tests: chunk 1 `oversized_or_malformed_choices_are_refused`; chunk 2
   `a_bad_handle_is_refused`, `a_duplicate_handle_is_refused`, `a_wrong_signature_is_refused`.

## Deliveries and chunks

One delivery, one landing: `CEL-I-071` = chunks .1–.4. Installing the `.portal` and the
`portals.conf` line is the author's switch after VAL (case b of the author's rules), not a landing.

An estimate by heuristic, not a measurement.

| Chunk | Depends on | Model | Reasoning | Why |
|---|---|---|---|---|
| CEL-I-071.1 · pure request model and gate | — | Opus 5.5 | medium | identity and refusal policy |
| CEL-I-071.2 · session-bus worker | .1 | Opus 5.5 | high | D-Bus, owner filter, deferred replies |
| CEL-I-071.3 · loop state, card view, copy | .1 | Opus 5.5 | high | keyboard proof, guard, lock, the other prompts |
| CEL-I-071.4 · wiring, duty, smoke phase, guards, contrib, documents | .2, .3 | Sonnet 5.5 | medium | follows the keyring's wiring site by site |
| CEL-I-071.R · final review | all | Fable 5.2 (Sonnet 5.5 at high if unavailable) | high | `/code-review`, up to three rounds; security-critical (author's rule of 2026-12-24) |

.2 and .3 run in parallel after .1 (disjoint files, own worktrees integrated by the session). Before
the review: `/simplify` on the code in the session, `stop-slop` on the documents.

---

### Task 1 (CEL-I-071.1): the request model, without a bus

**Files:**
- Create: `celestina-rs/crates/celestina-shell/src/access.rs`, `.../src/access/tests.rs`
  (`#[cfg(test)] mod tests;`); register `pub mod access;` in `.../src/lib.rs`.

**Interfaces:**
- Produces (`celestina_shell::access`):
  - `pub struct AppId(String)` with `pub fn parse(s: &str) -> Result<Option<AppId>, Refusal>` (`""`
    → `Ok(None)`), `pub fn as_str(&self) -> &str`.
  - `pub enum Identity { Host, Unverified(AppId), Verified { name: String, app_id: AppId } }`
  - `pub trait TrustedFiles { fn read_trusted(&self, path: &Path) -> Option<String>; }` (the IO
    seam: returns the content only when the trust rule of spec §4.2 holds); `pub const
    TRUSTED_DIRS: [&str; 3]`; `pub fn identity(app_id: Option<AppId>, files: &dyn TrustedFiles,
    locale: &Locale) -> Identity`.
  - `pub struct SystemFiles;` implementing `TrustedFiles` with `std::fs::canonicalize`, `metadata`
    (`MetadataExt::uid() == 0`, `mode() & 0o022 == 0`) on the file and each ancestor directory,
    and a read bounded to `MAX_DESKTOP_BYTES` 64 KiB.
  - `pub enum Kind { Camera, ScreenshotAlways, ScreenshotOnce, Location, Wallpaper, Generic { quote:
    String } }`; `pub fn kind(icon: Option<&str>, title: &str, subtitle: &str, body: &str) -> Kind`.
  - `pub enum Choice { Toggle { id: String, label: String, on: bool }, Pick { id: String, label:
    String, options: Vec<(String, String)>, selected: usize } }`; `pub fn choices(raw: &[(String,
    String, Vec<(String, String)>, String)]) -> Result<Vec<Choice>, Refusal>` (limits of spec §4.2:
    `MAX_CHOICES` 4, `MAX_OPTIONS` 8, `MAX_CHOICE_ID_BYTES` 64, labels `Limit::new(64, 256)`).
  - `pub struct Request { pub identity: Identity, pub kind: Kind, pub modal: bool, pub choices:
    Vec<Choice> }`.
  - `pub enum Ending { Granted, Denied, Unshown, Idle, Locked, Closed, Retired }` and `pub enum
    Reply { Response { code: u32, choices: Option<Vec<(String, String)>> }, Error }`; `pub fn
    reply(ending: Ending, choices: &[Choice]) -> Reply` (`Granted` → code 0 with the choices' ids and
    values, `"true"`/`"false"` for toggles; `Denied` → code 1, no choices; every other → `Error`).
  - `pub enum Refusal { BadAppId, BadChoices, BadHandle }` (no text of the caller inside).
  - `pub struct Gate` with `new(now: Instant)`, `admit(&mut self, now) -> Admission` (`Show`,
    `Queue`, `Refuse { notice: bool }`), `ended(&mut self, ending: Ending, now)`, `may_grab(&self,
    now) -> bool`; constants `MAX_QUEUED` 4, `MAX_SHOWN_PER_MINUTE` 6, `BACKOFF_ENDINGS` 3,
    `BACKOFF_COOLDOWN` 60 s, `REGRAB_GAP` 3 s. Before writing it, read `celestina_shell::polkit`'s
    queue and backoff: reuse it if it serves without a change to polkit; otherwise this own `Gate`.
  - Quote: `Limit::new(300, 1024)`; name: `Limit::new(60, 256)`.

- [ ] **Step 1: failing tests** in `access/tests.rs`:
  - `app_ids`: `""` → `Ok(None)`; `org.calisto.Spike`, `org.mozilla.firefox`, `io.github.a_b.C-d`
    accepted; `firefox`, `.org.x`, `org..x`, `org.1x`, `org.x/y`, 256 bytes → `BadAppId`.
  - `a_root_owned_desktop_file_gives_its_name` (fake `TrustedFiles` that serves
    `/usr/share/applications/org.mozilla.firefox.desktop` with `Name=Firefox`, `Name[es]=Firefox`) →
    `Verified { name: "Firefox", .. }`.
  - `a_user_owned_desktop_file_gives_no_name`, `a_symlink_into_home_gives_no_name`,
    `a_group_writable_directory_gives_no_name`: against `SystemFiles` on a temp tree (files owned by
    the test user, so uid ≠ 0) → `Unverified`. `xdg_data_home_is_never_read`: the fake records every
    path asked; only `TRUSTED_DIRS` joined with `<id>.desktop` appear.
  - `kinds`: the five icons of spec F5 → their kinds; screenshot with body `"x"` → `ScreenshotAlways`,
    `""` → `ScreenshotOnce`; `None` and `"camera"` → `Generic`, quote `"T — S"` from title `"T"`,
    subtitle `"S"`; subtitle empty → `"T"`; control characters stripped; 2 000 graphemes cut to 300.
  - `the_title_never_carries_the_incoming_text`: for every non-generic kind, nothing of `title`,
    `subtitle` or `body` is stored in the `Request`.
  - `oversized_or_malformed_choices_are_refused`: 5 choices, 9 options, a 65-byte id → `BadChoices`;
    an unknown initial id → first option selected; empty options + `"true"` → `Toggle { on: true }`.
  - `only_a_person_answers_with_a_response_code`: `Granted` → code 0, `Denied` → 1, the five others
    → `Error`; granted choices `[("remember","true"),("quality","sd")]`.
  - Gate: `the_seventh_in_a_minute_is_refused`, `three_unanswered_start_a_cooldown_with_one_notice`,
    `an_answer_resets_the_count`, `no_grab_within_three_seconds`, `a_fifth_waiting_is_refused`.
- [ ] **Step 2:** `cd celestina && cargo test --locked -p celestina-shell access::` → FAIL.
- [ ] **Step 3:** implement. **Step 4:** → PASS.
- [ ] **Step 5:** commit `celestina-maintenance: Add the access request model`.

### Task 2 (CEL-I-071.2): the session-bus worker

**Files:**
- Create: `celestina/src/providers/access/mod.rs` (`AccessWorker`, `AccessBus`, `AccessEvent`,
  `Status`, constants), `.../bus.rs` (bus thread and reader), `.../tests.rs`; register `pub mod
  access;` in `celestina/src/providers/mod.rs`.

**Interfaces:**
- Consumes: Task 1's types; `crate::bus_signal::{name_owner_change, BUS_DRIVER}`.
- Produces (`crate::providers::access`):
  - `pub const BUS_NAME: &str = "org.freedesktop.impl.portal.desktop.celestina-shell";`
    `pub const PATH: &str = "/org/freedesktop/portal/desktop";` `pub const INTERFACE: &str =
    "org.freedesktop.impl.portal.Access";` `pub const REQUEST_INTERFACE: &str =
    "org.freedesktop.impl.portal.Request";` `pub const PORTAL_NAME: &str =
    "org.freedesktop.portal.Desktop";` `pub const HANDLE_PREFIX: &str =
    "/org/freedesktop/portal/desktop/request/";` `CALL_TIMEOUT` 10 s, `READ_AHEAD` 64.
  - `pub enum AccessBus { Session, Address(String) }`.
  - `pub struct RequestId(u64)` (worker-assigned, never the handle).
  - `pub enum AccessEvent { Open { id: RequestId, request: celestina_shell::access::Request },
    Closed { id: RequestId }, Status(Status) }`; `pub enum Status { Owned, Queued,
    Unavailable(String), Lost }`.
  - `pub struct AccessWorker` with `pub fn spawn(bus: AccessBus, publish: impl Fn(AccessEvent) ->
    bool + Send + 'static, shutdown: &Arc<AtomicBool>) -> io::Result<AccessWorker>`, `pub fn
    answer(&self, id: RequestId, reply: celestina_shell::access::Reply)`, `pub fn retire(self) ->
    Reaper` (releases the name; every live call gets `Error`).

**The thread** (mirror `src/providers/keyring/bus.rs`): connect; create the `MessageIterator`
before any call; match rule for the driver's `NameOwnerChanged`; reader thread `access-read`;
`GetNameOwner(org.freedesktop.portal.Desktop)` → owner (absent = none: every call refused);
`RequestName(BUS_NAME, 0)` → `Owned`/`Queued`. The reader keeps only driver signals, our replies
and method calls on `PATH`/`INTERFACE` and on `HANDLE_PREFIX*`/`REQUEST_INTERFACE`. For a call:
sender ≠ owner → `AccessDenied` before the body is read. `AccessDialog`: signature must be
`osssssa{sv}`, else error; handle must start with `HANDLE_PREFIX` and not be live, else error;
`AppId::parse`, `choices`, `identity(.., &SystemFiles, ..)` (on the worker thread, never the loop),
`kind`; a `Refusal` → error reply; else keep the call's message (for the deferred reply) keyed by
`RequestId`, publish `Open`. `answer` → `Reply::Response` → method return `(u a{sv})` with
`choices` as `a(ss)` only when `Some`; `Reply::Error` → `org.freedesktop.DBus.Error.Failed`.
`Close` on a live handle → publish `Closed`, error to the held `AccessDialog`, return `()` to the
`Close`; on an unknown handle → `()`. Owner change → every held call dropped without a reply and
`Closed` published for each. `NameLost` → `Lost`, all `Closed`, thread ends.

- [ ] **Step 1: failing tests** on `PrivateBus`, a fake portal client that owns
  `org.freedesktop.portal.Desktop` and calls `AccessDialog` (pattern of
  `src/providers/keyring/tests.rs`):
  `the_worker_owns_the_backend_name`, `a_stranger_gets_access_denied_and_no_card`,
  `a_forged_owner_change_is_ignored` (signal sent by a client),
  `a_new_portal_owner_ends_the_old_requests`, `a_call_opens_a_request_with_the_parsed_model`
  (camera icon → `Kind::Camera`, `app_id` `org.calisto.Spike` → `Unverified`),
  `grant_returns_zero_and_choices`, `deny_returns_one_and_no_choices`,
  `an_error_reply_reaches_the_portal` (`Reply::Error` → the client sees a D-Bus error),
  `close_from_the_portal_replies_an_error_and_returns_unit`, `a_bad_handle_is_refused`,
  `a_duplicate_handle_is_refused`, `a_wrong_signature_is_refused`, `a_bad_app_id_is_refused`,
  `retire_releases_the_name_and_fails_live_calls`.
- [ ] **Step 2:** `cd celestina && cargo test --locked -p celestina providers::access` → FAIL.
- [ ] **Step 3:** implement. **Step 4:** → PASS.
- [ ] **Step 5:** commit `celestina-maintenance: Add the access backend's bus worker`.

### Task 3 (CEL-I-071.3): the loop's state and the card

**Files:**
- Create: `celestina/src/access/mod.rs` (`AccessPort`, `NAMESPACE`), `.../state.rs`
  (`AccessState`), `.../view.rs`, `.../state/tests.rs`; register `pub mod access;` in
  `celestina/src/lib.rs`.
- Modify: `celestina/src/copy.rs` (an "Access dialog" section: the spec's §4.4 constants, verbatim).

**Interfaces:**
- Consumes: Task 1's `Request`, `Identity`, `Kind`, `Choice`, `Ending`, `reply`, `Gate`; Task 2's
  `RequestId`; `PromptClock`, `PromptHost`, `Ctx`, `InputOutcome`, `MAP_TIMEOUT`, `DumpableWindow`,
  `polkit::view::{CARD_W, GLYPH_SIZE, dim}`.
- Produces:
  - `pub trait AccessPort { fn answer(&self, id: RequestId, reply: Reply); fn retire(self: Box<Self>)
    -> Reaper; }`; `pub const NAMESPACE: &str = "celestina-access-prompt";`
  - `AccessState` with `KeyringState`'s surface API (`new(port, origin, theme, reduced)`,
    `set_dumpable`, `set_locked(locked, ctx, host)`, `on_event(AccessEvent, ctx, host)`,
    `output_added`, `output_removed`, `input(surface, ev, now) -> InputOutcome`, `tick`,
    `needs_settle`, `settle`, `next_wake`, `frame`, `owns`, `keyboard_claimed`, `card_surface`,
    `set_appearance`, `shut_down(now, host)`).
  - view: `pub struct CardModel<'a>`; `pub fn card(theme, model, cx) -> View`; keys `access-card`,
    `access-choice-<n>`, `access-deny`, `access-grant`.

**The card:** spec §4.3 exactly (glyph names, roles, sizes); `Weight::Mono` for the id;
`check_capsule` and `segmented` for choices; `button(.., ButtonKind::Cancel, ..)` and
`button(.., ButtonKind::Main, enabled = !guard && phase == Asking, ..)`.

**Rules:** `Open` → `Gate::admit`: `Show` when nothing is up, not locked, `!host.prompt_elsewhere()`,
`gate.may_grab(now)`, an output exists; `Queue` keeps it; `Refuse` answers `Error` (and, with
`notice`, raises the cool-down notice through the host's notice path as polkit does). Map as
`KeyringState` does: close other keyboard surfaces; modal → `Fill` surfaces with scrim on every
output, card on the focused one; non-modal → one `Centred` surface sized to the card; `Exclusive`
on the card's surface; fresh `PromptClock`; `dumpable.open()`. Focus starts on deny. Keys follow
polkit's `key`/`newer`/`discard`. Pointer: record the time of the last `pointer.enter` on the card
surface; a press-release on `access-grant` grants only if that enter is after the guard ended.
Endings: grant → `Granted`; deny/Escape → `Denied`; `PromptClock::due` (proof, grace) → `Unshown`
+ unshown notice; idle → `Idle`; `MAP_TIMEOUT` → `Unshown`; `set_locked(true)` with a card up or
queued → `Locked` for each; `Closed` → retire without reply; `shut_down` → `Retired` for all. Each
ending: `port.answer(id, reply(ending, &choices))` (none for `Closed`), `gate.ended`, retire
surfaces, `dumpable.close()`, then the next queued request.

- [ ] **Step 1: failing tests** (`state/tests.rs`, fake `AccessPort` recording replies, fake
  `PromptHost`, the keyring tests' fixtures):
  `an_open_maps_a_card_with_exclusive_keyboard_and_dims_elsewhere`,
  `non_modal_maps_one_centred_surface_and_no_scrim`, `focus_starts_on_deny`,
  `enter_on_deny_focus_denies`, `escape_denies`, `tab_then_enter_grants`,
  `keys_pressed_before_the_enter_are_dropped`, `nothing_grants_inside_the_guard`,
  `a_pointer_already_on_grant_must_leave_and_come_back`, `a_click_outside_the_card_does_nothing`,
  `granted_choices_reach_the_port`, `an_unproven_keyboard_replies_an_error` (and one notice),
  `idle_replies_an_error`, `a_card_up_at_lock_is_retired_with_an_error`,
  `a_request_while_locked_is_refused_at_once`, `closed_retires_without_a_reply`,
  `waits_while_another_prompt_holds_the_keyboard`, `one_card_at_a_time_and_the_next_follows`,
  `the_dumpable_window_is_open_only_while_a_card_is_up`; view tests
  `the_card_text_is_the_shells_and_the_id` (for each `Kind`, the texts are exactly the §4.4
  constants plus the id, and the name for `Verified`), `unverified_shows_the_warning_line`,
  `host_has_no_id_row_and_the_suffix`, `generic_quotes_the_request`, `a_long_id_wraps_and_is_not_cut`
  (`assert_no_cut_labels`), `grant_is_disabled_during_the_guard`.
- [ ] **Step 2:** `cd celestina && cargo test --locked -p celestina access::` → FAIL.
- [ ] **Step 3:** implement. **Step 4:** → PASS; `cargo test --locked -p celestina keyring::` and
  `polkit::state` still pass.
- [ ] **Step 5:** commit `celestina-maintenance: Add the access card and its state`.

### Task 4 (CEL-I-071.4): wiring, duty, smoke phase, guards, contrib and documents

**Files:**
- Modify: `celestina-rs/crates/celestina-settings/src/shell_file.rs` (`Duties::access` before
  `bubbles`, `lenient_duty`, default off, doc comment as `keyring`'s; its settings tests);
  `celestina/src/test_support.rs` (quiet: off).
- Create: `celestina/src/access/duty.rs` (`AccessDuty` as `src/keyring/duty.rs`, an
  `AccessLauncher` seam, `SystemAccessLauncher` spawning `AccessWorker` on `AccessBus::Session`;
  `impl AccessPort for AccessWorker`).
- Modify: `celestina/src/message.rs` (`Access(AccessEvent)`, `AccessApply`, `AccessSettle`);
  `celestina/src/main.rs` (launcher slot, start when on); `celestina/src/app.rs`: field `access`
  beside `keyring`, `with_access`, duty change, `prompt_claims_keyboard` over three claims,
  `access_claims_keyboard`, each host's `prompt_elsewhere`, `access_run`/`access_apply`/
  `arm_access_timer`/`post_access_settle`/`access_input`, outputs, frame, input routing,
  appearance, the messages, and the lock lines as `keyring_lock_verdict` does.
- Create: `celestina/scripts/smoke/access.sh` (`# smoke-paths: celestina/src/access/`; nested
  `dev-session.sh --own-bus --monitor none`, duty `access` on, `--exit-after 5`: exit 0, no
  `panicked`, log `access: the backend owns org.freedesktop.impl.portal.desktop.celestina-shell`);
  add `access` to `phases` in `celestina/scripts/smoke.sh` before `keyring`, and to `duties()` in
  `celestina/scripts/smoke/common.sh`.
- Create: `celestina/tests/access_guards.rs` (style of `tests/keyring_guards.rs`):
  `no_unsafe_unwrap_expect_or_panic_in_production`, `no_interface_attribute_and_no_object_server`,
  `the_namespace_is_written_once`, `incoming_labels_and_icons_are_never_shown` (`deny_label`,
  `grant_label` and the `icon` value never reach `src/access/view.rs`),
  `no_xdg_data_home_in_the_identity_rule`, `the_app_text_is_not_logged_at_info`.
- Create: `celestina/contrib/xdg-desktop-portal/celestina-shell.portal` (spec §4.8, a comment head
  with install and rollback commands).
- Modify: `docs/standards/verification.md` "Sensitive paths" and `scripts/landing-tiers.toml`
  (decision 6); `python3 scripts/test-land-unit.py` still passes.
- Create: `celestina/docs/decisions/0032-portal-access-dialog.md` (decisions 1–5, the residual of
  spec §4.5, Q1's answer), `celestina/docs/evidence/2026-12-XX-cel-i-071-portal-access.md` (model
  and effort per chunk, review rounds and defects, `run N`, "no smoke unless asked", what stays
  unseen).
- Modify: `celestina/README.md` (feature and duty), `celestina/STATUS.md`,
  `celestina/VALIDATION.md` (row below), the ledger row.

- [ ] **Step 1: failing tests:** `tests/duty_files.rs`, settings `access_fails_closed_and_defaults_off`,
  app `prompt_claims_keyboard_covers_three_prompts`, `a_lock_line_reaches_the_access_state`,
  `tests/access_guards.rs`.
- [ ] **Step 2:** fail. **Step 3:** implement. **Step 4:** `cargo fmt`, `python3
  scripts/session-checks.py celestina` → pass; `bash scripts/check-architecture-contract.sh` →
  pass; `celestina/scripts/smoke.sh --list` shows `access`.
- [ ] **Step 5:** `/simplify`, `stop-slop`; commit `celestina-maintenance: Wire the access dialog
  into the shell`; `git diff --numstat origin/main...` for the evidence.
- **Exit:** CEL-I-071.R (`/code-review`, up to three rounds, Fable 5.2 high); fix the unit's defects
  after the last round; stop and give the author the landing command; the landing waits for the
  blocking smoke phases (critical tier).

**Ledger row** intended change: "Add the portal's access dialog: the shell owns
`org.freedesktop.impl.portal.desktop.celestina-shell` and serves
`org.freedesktop.impl.portal.Access` with the polkit card's family (Spanish copy of its own by
request kind, the real app id, a name only from a root-owned desktop entry, choices), obeys only the
owner of `org.freedesktop.portal.Desktop`, answers an error (never a stored no) when the person did
not answer, shows nothing while locked and never with the polkit or keyring card; duty `access`,
off by default; the `.portal` in `celestina/contrib/xdg-desktop-portal/` is installed by the author
(the author's request of 2026-12-25; preview variant A approved 2026-12-25; design
`docs/superpowers/specs/2026-12-25-celestina-portal-access-design.md`; plan
`docs/superpowers/plans/2026-12-25-celestina-portal-access-plan.md`)". VAL: `VAL-CEL-I-071`.

**VALIDATION.md row:**

```markdown
## VAL-CEL-I-071 — Portal permissions ask with the shell's card

- **Status:** pending
- **Related implementation:** CEL-I-071
- **Requires:** the deployed shell after CEL-I-071, `"access": "on"` under `duties`; the `.portal`
  from `celestina/contrib/xdg-desktop-portal/` copied to `~/.local/share/xdg-desktop-portal/portals/`,
  `org.freedesktop.impl.portal.Access=celestina-shell` in `~/.config/xdg-desktop-portal/portals.conf`,
  `systemctl --user restart xdg-desktop-portal`; `CODIGO/spikes/calisto-f5/run.sh`
- **Procedure:** (1) `run.sh org.calisto.Spike camera`; at the card press Enter at once. (2) Run it
  again; Tab, Enter. (3) Read the store row (`gdbus call --session -d
  org.freedesktop.impl.portal.PermissionStore -o /org/freedesktop/impl/portal/PermissionStore -m
  org.freedesktop.impl.portal.PermissionStore.Lookup devices camera`), then delete it (`… .Delete
  devices camera`). (4) Run (1) and leave the card 2 minutes. (5) Run (1) and lock the session before
  answering. (6) Take the duty off and run (1)
- **Pass condition:** (1) the shell's card (not GTK's), Spanish, "Nombre sin verificar" and
  `org.calisto.Spike`, dims every monitor, takes the keyboard; Enter denies (focus on "No
  permitir"). (2) grants; the probe prints `AccessCamera code 0`. (3) the row says `yes` for (2) and
  is gone after the delete. (4) the card closes; no row is stored. (5) the card goes under the lock;
  no row is stored. (6) the camera request fails and nothing is stored (the shell holds no name);
  the way back to gtk is removing the `portals.conf` line
- **Result:** not run
- **Evidence:** none
```

## What stays unseen before the author's live check

The real compositor blur under the card; the card on DP-1 at scale 1.5; a non-modal screenshot
request (the spike's probe has no screenshot `modal=false` mode); `choices` (no caller in 1.22.2).
