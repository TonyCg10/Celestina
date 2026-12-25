# CEL-I-072 · NetworkManager's secrets asked by the shell — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development. Steps use
> `- [ ]`. Read the root `AGENTS.md`, `celestina/AGENTS.md`, `docs/standards/verification.md`, the
> spec, ADR 0029 and the keyring plan (`docs/superpowers/plans/2026-12-04-celestina-keyring-prompter-plan.md`)
> first. **Large unit, security path: its own session, up to three review rounds with another
> model.** No per-chunk reviewer: the session reads each diff; the final review is the gate. Chunk
> subagents do not land: they read neither `docs/contracts/landing.md` nor the ledger, and write no
> plans.

**Goal:** the shell is the session's NetworkManager secret agent and asks every interactive secret
(Wi-Fi, WEP, 802.1X, VPN, SIM PIN, other) on the polkit card's family; the secret moves from the
field into the one D-Bus reply; `nm-applet` can then leave the session.

**Architecture:** pure request model in `celestina_shell::nm_secrets` (parse, kind, facts, fields,
reply shape, gate). A system-bus worker `celestina/src/providers/nm_agent/` serves
`/org/freedesktop/NetworkManager/SecretAgent`, obeys only the owner of
`org.freedesktop.NetworkManager`, registers with `VPN_HINTS`, holds each `GetSecrets` header and
answers later, and runs a trusted VPN auth-dialog in external-UI mode. The loop's
`celestina/src/nm_secrets/` maps the card as `src/keyring/` maps its own (proof, lock, the other
prompts, waiting phase). Duty `nm_secrets`, off by default.

**Tech stack:** Rust; zbus 5 blocking API, no object server (as `src/providers/keyring/bus.rs`);
`celestina-ui` (`Secret`, `SecretFieldState`), `celestina-app::controls` (`button`,
`secret_text_field_of_enabled`), `zeroize`. No new crate.

**Spec:** `docs/superpowers/specs/2026-12-25-celestina-nm-secrets-design.md`. **Approved preview:**
variant A, decisions 2–4 as recommended, 2026-12-25,
`/home/toni/CODIGO/previews/2026-12-25-nm-secretos/index.html` (§1 comparison, §3 thirteen states,
§4 lock, §5 table per request, §6 rules).

## Global Constraints

- Size **large**, security path (secrets, prompt family). Landing tier **critical**; it waits for
  the blocking smoke phases (`celestina/AGENTS.md`). Kind `milestone`. Review up to **three** rounds,
  another model.
- **Start after `CEL-I-071` lands**: both change `App::prompt_claims_keyboard` and the prompt hosts
  in `celestina/src/app.rs`. Open the worktree from that `main`.
- Session: `scripts/worktree.sh open celestina CEL-I-072`; declare the ledger row in
  `celestina/docs/plans/active/2026-11-25-cel-tracks.md` (status `in progress`) first; commits use
  `celestina-maintenance:`; land with `python3 scripts/land-unit.py unit/celestina/CEL-I-072 --kind
  milestone` from the canonical checkout **only on the author's word**.
- Compile: chunks `cd celestina && cargo check -p <crate>` and `cargo test --locked -p <crate>
  <filter>` only (`cargo test --locked -p celestina-shell nm_secrets::`, `cargo test --locked -p
  celestina nm_`). With every chunk done: `cargo fmt`, then `python3 scripts/session-checks.py
  celestina` once, and `bash scripts/check-architecture-contract.sh`. `CARGO_BUILD_JOBS=3`.
- Test safety: never run `celestina` against the live session; never register an agent with the
  real NetworkManager; never change the author's NM profiles, `/etc/NetworkManager` or autostart.
  Bus tests run a private `dbus-daemon` (`crate::tray::test_bus::PrivateBus`) with a fake
  `AgentManager` that owns `org.freedesktop.NetworkManager` on it.
- Copy: Spanish only in `celestina/src/copy.rs`, exactly the spec's strings (§4.2–§4.7); repository
  text English; dark scheme only.
- `unsafe` forbidden; no production `unwrap`/`expect`/`panic!`; bus input hostile and bounded
  (spec §4.2); a journal line carries fixed tokens only (ADR 0029 decision 6): no connection name,
  SSID, path, hint or text NM sent.
- No smoke run in the session (author's rule of 2026-12-17); the landing runs its blocking phases.

## Decisions taken in this plan (for the author to check)

1. **Share the leaves, not the states.** Reused as they are: `PromptClock`, `PromptHost`
   (`prompt_elsewhere`), `polkit::state::{Ctx, InputOutcome, MAP_TIMEOUT}`, `polkit::view::{CARD_W,
   GLYPH_SIZE, dim}`, `display_text::sanitise_display`, `bus_signal::name_owner_change`, polkit's
   `Queue` if it serves without a change to polkit (else an own `Gate` with the same constants).
   `NmSecretState` is its own type, as `KeyringState` is.
2. **Four prompts never hold the keyboard together.** `prompt_claims_keyboard` covers polkit,
   keyring, access and this card; a request waits in the queue while another claims.
3. **The person not answering is `UserCanceled`; the shell not able to ask is `NoSecrets`**
   (spec §4.2, §4.7). NM's own cancel is `AgentCanceled`.
4. **`SaveSecrets` / `DeleteSecrets` reply empty and store nothing** (approved decision 2).
5. **While registered, the sheet stops calling `rejoin`** (approved decision 3, spec §4.8); duty
   off or registration refused keeps today's path.
6. **Sensitive paths grow**: `celestina/src/nm_secrets`, `celestina/src/providers/nm_agent`,
   `celestina-rs/crates/celestina-shell/src/nm_secrets.rs` and `src/nm_secrets/`,
   `celestina/tests/nm_secret_*.rs` join `docs/standards/verification.md` "Sensitive paths" and
   `scripts/landing-tiers.toml` `sensitive`.

## Review Focus

1. **A caller that is not NM** (another process, NM restarted under a new unique name, a forged
   `NameOwnerChanged`): `PermissionDenied`, no card. Tests: chunk 2
   `a_stranger_gets_permission_denied_and_no_card`, `a_forged_owner_change_is_ignored`,
   `a_new_nm_owner_ends_old_requests_and_registers_again`.
2. **The secret's copies**: none outside the field, the `SecretReply` and the reply buffer. Tests:
   `tests/nm_secret_guard.rs` (derives, formatting traits, `tracing` in the secret modules); chunk 3
   `submit_leaves_the_fields_empty`; chunk 2 `the_reply_buffer_is_zeroized_type`.
3. **A card while locked or without the keyboard**: chunk 3 `a_card_up_at_lock_answers_user_canceled`,
   `a_request_while_locked_answers_no_secrets_without_a_card`, `an_unproven_keyboard_answers_user_canceled`.
4. **The VPN dialog**: an untrusted `.name` or binary, a plugin without external UI, a dialog that
   hangs or floods stdout. Tests: chunk 2 `an_untrusted_auth_dialog_is_never_run`,
   `a_hanging_dialog_is_killed_after_five_seconds`, `stdout_over_64k_is_refused`,
   `no_secret_is_written_to_the_dialog`.
5. **Hostile connections**: 10 000 settings, a 1 MB SSID, wrong variant types, a non-UTF-8 SSID.
   Tests: chunk 1 `oversized_connections_are_invalid`, `wrong_types_are_invalid`,
   `a_non_utf8_ssid_reads_unnamed`.

## Deliveries and chunks

One delivery, one landing: `CEL-I-072` = chunks .1–.4. Hiding `nm-applet` is the author's switch
after VAL (case b of the author's rules), not a landing.

An estimate by heuristic, not a measurement.

| Chunk | Depends on | Model | Reasoning | Why |
|---|---|---|---|---|
| CEL-I-072.1 · pure request model, reply shape, gate | — | Opus 5.5 | medium | parsing hostile maps, refusal policy |
| CEL-I-072.2 · system-bus worker and VPN external UI | .1 | Opus 5.5 | high | D-Bus, owner filter, deferred replies, child process |
| CEL-I-072.3 · loop state, card view, copy | .1 | Opus 5.5 | high | keyboard proof, lock, multi-field focus, waiting phase |
| CEL-I-072.4 · wiring, duty, sheet change, guards, ADR, documents | .2, .3 | Sonnet 5.5 | medium | follows the keyring's wiring site by site |
| CEL-I-072.R · final review | all | Fable 5.2 (Sonnet 5.5 at high if unavailable) | high | `/code-review`, up to three rounds; security-critical (author's rule of 2026-12-24) |

.2 and .3 run in parallel after .1 (disjoint files, own worktrees integrated by the session). Before
the review: `/simplify` on the code in the session, `stop-slop` on the documents.

---

### Task 1 (CEL-I-072.1): the request model, without a bus

**Files:**
- Create: `celestina-rs/crates/celestina-shell/src/nm_secrets.rs`, `.../src/nm_secrets/tests.rs`;
  register `pub mod nm_secrets;` in `.../src/lib.rs`.

**Interfaces** (`celestina_shell::nm_secrets`):
- Constants: `AGENT_PATH = "/org/freedesktop/NetworkManager/SecretAgent"`, `AGENT_IDENTIFIER =
  "org.celestina.shell.secrets"`, `NM_NAME = "org.freedesktop.NetworkManager"`, `ERROR_PREFIX =
  "org.freedesktop.NetworkManager.SecretAgent."`; flags `ALLOW_INTERACTION` 0x1, `REQUEST_NEW` 0x2,
  `USER_REQUESTED` 0x4, `WPS_PBC_ACTIVE` 0x8, `NO_ERRORS` 0x4000_0000, `ONLY_SYSTEM` 0x8000_0000;
  `CAP_VPN_HINTS` 0x1; bounds `MAX_SETTINGS` 64, `MAX_KEYS` 256, `MAX_VALUE_BYTES` 4096,
  `MAX_HINTS` 32, `MAX_HINT_BYTES` 1024, `MAX_VPN_FIELDS` 4.
- `pub enum Value { Str(String), Bytes(Vec<u8>), U32(u32), StrMap(Vec<(String, String)>), Other }`
  and `pub type Settings = Vec<(String, Vec<(String, Value)>)>` (the bus side converts; secret-like
  keys (`psk`, `password`, `pin`, `wep-key*`, `private-key-password`, `vpn.secrets`) are never
  converted: dropped at the boundary).
- `pub enum Kind { WifiPersonal { sae: bool }, WifiWep { index: u8 }, Enterprise { eap: Eap },
  EnterpriseTls, Vpn { service: String }, SimPin, Other { conn_type: String } }`.
- `pub struct Fact { pub label: &'static str, pub value: String, pub mono: bool }`;
  `pub struct FieldSpec { pub key: String, pub label: FieldLabel, pub digits_only: bool, pub max_chars: usize }`
  (`FieldLabel::Fixed(&'static str)` or `FieldLabel::Plugin(String)`).
- `pub struct Request { pub path: String, pub setting: String, pub kind: Kind, pub name: String,
  pub facts: Vec<Fact>, pub fields: Vec<FieldSpec>, pub quote: Option<String>, pub request_new: bool,
  pub interactive: bool, pub no_errors: bool }`;
  `pub fn parse(connection: &Settings, path: &str, setting: &str, hints: &[String], flags: u32)
  -> Result<Request, Refusal>` (spec §4.2 table, facts and limits; VPN fields come later from the
  worker through `Request::with_vpn_fields(Vec<FieldSpec>)`).
- `pub enum Refusal { InvalidConnection, NoSecrets }` (no text of the caller inside).
- `pub enum Ending { Answered, Canceled, Unshown, Locked, Expired, NmCanceled }`;
  `pub fn error_name(ending: Ending) -> Option<&'static str>` (`Answered` → `None`; `Canceled`,
  `Unshown`, `Locked`, `Expired` → `UserCanceled`; `NmCanceled` → `AgentCanceled`).
- `pub fn reply_layout(setting: &str, keys: &[String], vpn: bool) -> ReplyLayout` (where each secret
  goes: `{setting: {key: s}}` or `{"vpn": {"secrets": {key: s}}}`); no secret value in this module.
- Gate as spec §4.7 (`MAX_QUEUED` 4, `MAX_SHOWN_PER_MINUTE` 6, `BACKOFF_ENDINGS` 3,
  `BACKOFF_COOLDOWN` 60 s, `REGRAB_GAP` 3 s); `NmCanceled` does not count toward the backoff.

- [ ] **Step 1: failing tests** in `nm_secrets/tests.rs`:
  - `wifi_kinds`: `wpa-psk` → `WifiPersonal { sae: false }`, facts `Red`, `Seguridad = "WPA2
    Personal"`, field `psk`; `sae` → `"WPA3 Personal"`; `none` with `wep-tx-keyidx 2` → `WifiWep
    { index: 2 }`, field `wep-key2`, label `"Clave WEP"`.
  - `enterprise_kinds`: eap `["peap"]`, identity `antonio@uni.es` → facts with `"WPA2 Empresa
    (PEAP)"` and `Identidad`, field `password`; eap `["tls"]` → field `private-key-password`; empty
    identity → no `Identidad` fact.
  - `vpn_facts`: service `org.freedesktop.NetworkManager.openvpn`, data `username=antonio` → `Tipo =
    "OpenVPN"`, `Usuario = "antonio"`; unknown service → mono fact with the service type; hint
    `x-vpn-message:Enter Authenticator Code` → `quote`.
  - `sim_pin`: setting `gsm`, hints `["pin"]` → `SimPin`, digits only, max 8.
  - `without_interaction_is_no_secrets`; `request_new_is_kept`; `no_errors_is_kept`.
  - `oversized_connections_are_invalid` (65 settings, 257 keys, 4097-byte value, 33 hints);
    `wrong_types_are_invalid` (`connection.id` as `U32`); `a_non_utf8_ssid_reads_unnamed`;
    `control_characters_are_sanitised`; `secret_keys_never_reach_the_request`.
  - `only_an_answer_has_no_error`: exhaustive `match` over `Ending`.
  - `reply_layouts`: Wi-Fi, 802.1X, VPN.
  - Gate: `the_seventh_in_a_minute_is_refused`, `three_unanswered_start_a_cooldown_with_one_notice`,
    `an_nm_cancel_does_not_count`, `a_fifth_waiting_is_refused`.
- [ ] **Step 2:** `cd celestina && cargo test --locked -p celestina-shell nm_secrets::` → FAIL.
- [ ] **Step 3:** implement. **Step 4:** → PASS.
- [ ] **Step 5:** commit `celestina-maintenance: Add the NetworkManager secret request model`.

### Task 2 (CEL-I-072.2): the system-bus worker and the VPN dialog

**Files:**
- Create: `celestina/src/providers/nm_agent/mod.rs` (`NmAgentWorker`, `NmAgentBus { System,
  Address(String) }`, `NmAgentEvent`, `Status`), `.../bus.rs` (bus thread and reader as
  `providers/keyring/bus.rs`), `.../vpn.rs` (trusted auth-dialog runner), `.../reply.rs`
  (`SecretReply` and the reply builder; secret module), `.../tests.rs`; register in
  `celestina/src/providers/mod.rs`.

**Behaviour:** spec §4.1, §4.4 (reply), §4.5, §4.6.
- Registers with `RegisterWithCapabilities(AGENT_IDENTIFIER, CAP_VPN_HINTS)` after it serves the
  path; tracks `NameOwnerChanged` for `NM_NAME` from `org.freedesktop.DBus` only; a new owner drops
  the old pending headers and registers again; a refused registration waits for an owner change.
- `GetSecrets`: sender ≠ owner → `PermissionDenied`; `parse` refusal → its error at once; else the
  header is kept and `NmAgentEvent::Asked { id, request }` goes to the loop. `NmAgentPort::answer(id,
  Result<SecretReply, Ending>)` replies once; a second answer for the same id is ignored.
- `CancelGetSecrets` → `NmAgentEvent::Canceled { id }` and `AgentCanceled` to the pending call.
- `SaveSecrets`, `DeleteSecrets`: empty reply.
- `SecretReply`: holds `Vec<(String, Zeroizing<Vec<u8>>)>` filled by `Secret::write_line_to` (newline
  cut); built into the `a{sa{sv}}` at send time; no `Clone`, `Debug`, `Display`, `Serialize`; the
  file makes no `tracing` call.
- `vpn.rs`: trust rule and command line of spec §4.5; `std::process::Command` with `env_clear()`,
  `LANG`/`LC_ALL` copied, `PATH=/usr/bin`; stdout read on a thread with a 5 s deadline and 64 KiB cap,
  then `kill` + `wait`; key-file parsed by a small strict reader (groups, `key=value`, no escapes
  beyond `\n`, `\t`, `\\`).
- Read the NM 1.58.1 secret-request timeout from the source (`src/core/settings/nm-agent-manager.c`,
  `nm-secret-agent.c`) and pin it as `NM_WAIT` with the file and line in a comment; the loop expires a
  card at `NM_WAIT - 10 s`.
- Before relying on the external-UI protocol, run `/usr/lib/nm-openvpn-auth-dialog -u
  00000000-0000-0000-0000-000000000000 -n test -s org.freedesktop.NetworkManager.openvpn
  --external-ui-mode -i` with `DATA_KEY=connection-type`/`DATA_VAL=password` and
  `username=antonio` on stdin; save the output as `nm_agent/fixtures/openvpn-external-ui.ini` and
  parse it in a test. If the output does not match spec §4.5, stop and tell the author.

- [ ] **Step 1: failing tests** in `nm_agent/tests.rs` (private bus + fake NM owning `NM_NAME`):
  `it_registers_with_vpn_hints`, `a_stranger_gets_permission_denied_and_no_card`,
  `a_forged_owner_change_is_ignored`, `a_new_nm_owner_ends_old_requests_and_registers_again`,
  `a_refused_registration_is_not_retried`, `an_answer_reaches_nm_as_psk`,
  `a_cancel_answers_agent_canceled`, `save_and_delete_reply_empty`,
  `without_interaction_answers_no_secrets_at_once`, `a_second_answer_is_ignored`,
  `the_reply_buffer_is_zeroized_type`; vpn: `the_fixture_gives_one_password_field`,
  `an_untrusted_auth_dialog_is_never_run` (temp tree owned by the test user),
  `a_plugin_without_external_ui_answers_no_secrets`, `a_hanging_dialog_is_killed_after_five_seconds`
  (a fake dialog script), `stdout_over_64k_is_refused`, `no_secret_is_written_to_the_dialog`.
- [ ] **Step 2:** `cargo test --locked -p celestina nm_agent` → FAIL. **Step 3:** implement.
  **Step 4:** → PASS.
- [ ] **Step 5:** commit `celestina-maintenance: Add the NetworkManager secret agent's bus worker`.

### Task 3 (CEL-I-072.3): the loop's state, the card and the copy

**Files:**
- Create: `celestina/src/nm_secrets/mod.rs`, `.../state.rs` (`NmSecretState`), `.../view.rs`,
  `.../state/tests.rs`; modify `celestina/src/copy.rs` (spec strings, prefix `NMS_`).

**Behaviour:** spec §4.3, §4.4 (waiting), §4.7.
- One card; surfaces and keyboard proof as `src/keyring/state.rs`; namespace
  `celestina-nm-secret`; phases Preparing → Asking → Waiting.
- One `celestina_ui::Secret` per field; focus order fields → Cancelar → main; Enter in a field
  submits when every field has content; Esc cancels; digits-only fields drop other keys; keys before
  the proof are dropped.
- Submit moves every `Secret` into a `SecretReply` (via a constructor the worker's `reply.rs`
  exposes) and enters Waiting keyed `(path, setting)`; a new request for that key with `REQUEST_NEW`
  reuses the card with `STEP_WRONG_SECRET` (SIM: `NMS_PIN_WRONG`); activated, other failure or 30 s
  closes it.
- Lock: card up → wipe, `Ending::Locked`, notice after unlock; request while locked → answered by
  the worker as `NoSecrets` on the loop's word (`NmAgentPort::refuse(id)`), notice after unlock.
- `REQUEST_NEW` on a fresh card: error `NMS_SAVED_FAILED` (SIM `NMS_PIN_SAVED_FAILED`).

- [ ] **Step 1: failing tests** in `state/tests.rs` (fakes of the worker port and the host):
  `the_card_waits_for_the_keyboard_proof`, `an_unproven_keyboard_answers_user_canceled`,
  `keys_before_the_proof_are_dropped`, `main_is_disabled_until_every_field_has_content`,
  `enter_in_a_field_submits`, `escape_cancels_with_user_canceled`, `submit_leaves_the_fields_empty`,
  `a_new_request_for_the_same_key_reuses_the_card_with_the_error`,
  `waiting_closes_on_activation_failure_or_thirty_seconds`, `request_new_on_a_fresh_card_says_the_saved_one_failed`,
  `digits_only_drops_letters`, `a_card_up_at_lock_answers_user_canceled`,
  `a_request_while_locked_answers_no_secrets_without_a_card`, `nm_cancel_closes_without_a_notice`,
  `the_card_expires_before_nm_gives_up`; view: `one_field_per_secret_with_its_label`,
  `facts_follow_the_kind`, `the_quote_is_labelled_lo_que_dice_el_servidor`.
- [ ] **Step 2:** `cargo test --locked -p celestina nm_secrets` → FAIL. **Step 3:** implement.
  **Step 4:** → PASS.
- [ ] **Step 5:** commit `celestina-maintenance: Add the NetworkManager secret card and its state`.

### Task 4 (CEL-I-072.4): wiring, duty, sheet, guards, ADR and documents

**Files:**
- Modify: `celestina-rs/crates/celestina-settings/src/shell_file.rs` (`Duties::nm_secrets`,
  `lenient_duty`, default off, doc comment as `keyring`'s; its tests); `celestina/src/test_support.rs`
  (quiet: off).
- Create: `celestina/src/nm_secrets/duty.rs` (as `src/keyring/duty.rs`, a launcher seam spawning
  `NmAgentWorker` on `NmAgentBus::System`).
- Modify: `celestina/src/message.rs`; `celestina/src/main.rs` (start when on); `celestina/src/app.rs`
  (field beside `keyring`, `prompt_claims_keyboard` over four claims, each host's
  `prompt_elsewhere`, input routing, outputs, frame, lock lines as `keyring_lock_verdict`, the
  activation result from the network lane to the waiting card).
- Modify: `celestina/src/connectivity/network.rs` and the sheet's step: while the agent reports
  `Status::Registered`, a saved passphrase row failing `WrongSecret` offers a plain `Join`, not the
  password step, and `rejoin` is not called (spec §4.8); tests
  `a_registered_agent_turns_wrong_secret_into_a_plain_join`, `without_the_agent_rejoin_stays`.
- Create: `celestina/tests/nm_secret_guard.rs` (as `connectivity_secret_guard.rs`, over
  `providers/nm_agent/reply.rs` and the secret parts of `nm_secrets/state.rs`) and
  `celestina/tests/nm_secret_guards.rs` (as `keyring_guards.rs`: no `unsafe`/`unwrap`/`expect`/
  `panic!`, no object server, the namespace written once, no connection text logged).
- Modify: `docs/standards/verification.md` "Sensitive paths" and `scripts/landing-tiers.toml`
  (decision 6); `python3 scripts/test-land-unit.py` still passes.
- Create: `celestina/docs/decisions/0033-networkmanager-secrets-are-asked-by-the-shells-agent.md`
  (number provisional: CEL-I-071 takes 0032; amends ADR 0029 decisions 1 and 8 and its first Alternative; decisions 1–6;
  the zbus copy residual), `celestina/docs/evidence/2026-12-XX-cel-i-072-nm-secrets.md` (model and
  effort per chunk, review rounds and defects, `run N`, "no smoke in the session", what stays
  unseen).
- Modify: `celestina/README.md` (feature and duty), `celestina/STATUS.md`, `celestina/VALIDATION.md`
  (row below), the ADR index, the ledger row.

- [ ] **Step 1: failing tests:** settings `nm_secrets_fails_closed_and_defaults_off`, app
  `prompt_claims_keyboard_covers_four_prompts`, `a_lock_line_reaches_the_nm_secret_state`, the sheet
  tests above, both guard files.
- [ ] **Step 2:** fail. **Step 3:** implement. **Step 4:** `cargo fmt`, `python3
  scripts/session-checks.py celestina` → pass; `bash scripts/check-architecture-contract.sh` → pass.
- [ ] **Step 5:** `/simplify`, `stop-slop`; commit `celestina-maintenance: Wire the NetworkManager
  secret agent into the shell`; `git diff --numstat origin/main...` for the evidence.
- **Exit:** CEL-I-072.R (`/code-review`, up to three rounds, Fable 5.2 high); fix the unit's defects
  after the last round; stop and give the author the landing command; the landing waits for the
  blocking smoke phases (critical tier).

**Ledger row** intended change: "Add the shell's NetworkManager secret agent: it serves
`org.freedesktop.NetworkManager.SecretAgent` on the system bus, registers with VPN hints, obeys only
the owner of `org.freedesktop.NetworkManager`, and asks Wi-Fi, WEP, 802.1X, VPN (external-UI
auth-dialogs from root-owned plugins), SIM PIN and other secrets on the polkit card's family with
Spanish copy of its own; the secret moves from the field into the one reply; nothing is stored; a
changed password updates the same profile and the sheet stops replacing it; nothing is asked while
locked; duty `nm_secrets`, off by default (the author's request of 2026-12-25; preview variant A
approved 2026-12-25; design `docs/superpowers/specs/2026-12-25-celestina-nm-secrets-design.md`; plan
`docs/superpowers/plans/2026-12-25-celestina-nm-secrets-plan.md`)". VAL: `VAL-CEL-I-072`.

**VALIDATION.md row:**

```markdown
## VAL-CEL-I-072 — NetworkManager asks its secrets with the shell's card

- **Status:** pending
- **Related implementation:** CEL-I-072
- **Requires:** the deployed shell after CEL-I-072, `"nm_secrets": "on"` under `duties`, the shell
  restarted; `nm-applet` stopped for the test with
  `systemctl --user stop 'app-nm\x2dapplet@autostart.service'` (it comes back at the next login)
- **Procedure:** (1) `nmcli connection clone "Tonys 1" "Tonys prueba"`, then
  `nmcli connection modify "Tonys prueba" connection.autoconnect no 802-11-wireless-security.psk
  contrasena-mala`, then `nmcli connection up "Tonys prueba"`. (2) At the card type the real
  password and press Enter. (3) `nmcli connection up "Tonys prueba"` again with the modify of (1)
  repeated; at the card press Esc. (4) Repeat (1) and lock the session (`loginctl lock-session`)
  before answering; unlock. (5) Optional VPN: `nmcli connection add type vpn vpn-type openvpn con-name
  prueba-vpn vpn.data "remote=192.0.2.1, connection-type=password, username=antonio,
  password-flags=2"`, then `nmcli connection up prueba-vpn`; press Esc. (6) Clean up:
  `nmcli connection delete "Tonys prueba"` and `nmcli connection delete prueba-vpn`
- **Pass condition:** (1) the shell's card (not nm-applet's), Spanish, "Red · Tonys prueba",
  "WPA2 Personal", the red line "La contraseña guardada no funcionó…", every monitor dimmed, the
  keyboard taken. (2) "Conectando…", then the card closes and the profile is active; `nmcli -t -f
  connection.uuid connection show "Tonys prueba"` gives the same UUID as before (same profile). (3)
  the card closes, no notice, the connection fails. (4) the card goes before the lock shows; after
  unlock the notice "«Tonys prueba» no se conectó". (5) the VPN card with "Tipo · OpenVPN" and
  "Usuario · antonio" and one password field. Then the author hides nm-applet:
  `~/.config/autostart/nm-applet.desktop` with `[Desktop Entry]` and `Hidden=true`
- **Result:** not run
- **Evidence:** none
```

## What stays unseen before the author's live check

The real compositor blur under the card; the card on DP-1 at scale 1.5; 802.1X and SIM PIN against
real networks and modems (the author has neither: unit tests only); a VPN server challenge
(`x-vpn-message:`) from a real server.
