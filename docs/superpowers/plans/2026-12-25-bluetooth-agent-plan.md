# BT-1 · Bluetooth pairing, authorization and incoming files in the Island — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development. Steps use
> `- [ ]`. Read the root `AGENTS.md`, `celestina/AGENTS.md`, `cuprita/AGENTS.md`,
> `docs/standards/verification.md` and the spec first. Large unit, one delivery, one landing.
> No per-chunk reviewer: the session reads each diff; the final review is the gate. Chunk subagents do
> not land: they read neither `docs/contracts/landing.md` nor the ledger, and write no plans.

**Goal:** every question BlueZ and obexd ask the person (pairing codes, pairing without a code, a
service of an unpaired device, an incoming file) is a step of the Island's Bluetooth sheet, always;
files land in Descargas with progress in the Island; nothing is asked while locked; Cuprita stops
serving its own agent.

**Architecture:** `cuprita-core` keeps the only agent code: `bluez::agent` gains two request kinds,
new `bluez::obex` serves `org.bluez.obex.Agent1` and watches `Transfer1`. The shell's
`connectivity::pairing` maps them to `PairingAsk`; new `connectivity::obex` owns the obex agent, the
transfer and the move to the download dir. The Island draws three new steps, parks asks it cannot
show, shows a transfer capsule and posts `NoticeSource::Bluetooth` notices. The lock line answers
every ask no.

**Tech stack:** Rust; zbus 5 (blocking + `#[interface]` as `agent.rs`); `celestina-ui`,
`celestina-app::controls`; the shell's notice path. No new crate.

**Spec:** `docs/superpowers/specs/2026-12-25-bluetooth-agent-design.md`. **Approved preview:**
version 2, step A, P1, 2026-12-25, `/home/toni/CODIGO/previews/2026-12-25-bluetooth-agent/index.html`.

## Global Constraints

- Unit `BT-1` (confirm the id is free in `docs/plans/active/2026-11-25-cel-tracks-docs.md`; else
  the next `BT-n`), suite scope, prefix `suite:`, kind `milestone`. Projects: `celestina`,
  `celestina-rs`, `cuprita`. Review up to **two** rounds, another model.
- Session: `scripts/worktree.sh open suite BT-1`; declare the ledger row (status `in progress`)
  first; branch commits `suite-maintenance:`; land with `python3 scripts/land-unit.py
  unit/suite/BT-1 --kind milestone` from the canonical checkout when the review is closed (the
  author asked to carry on to the landing command; stop and give it if the session cannot run it).
- Compile while working (`CARGO_BUILD_JOBS=3`): `cd celestina-rs && cargo check -p cuprita-core`,
  `cargo test --locked -p cuprita-core bluez::`; `cd celestina && cargo check`,
  `cargo test --locked -p celestina connectivity::` / `island::`; `cd cuprita && cargo check`,
  `cargo test --locked bluetooth::`. With every chunk done: `cargo fmt` in each, then
  `python3 scripts/session-checks.py celestina-rs`, `… celestina`, `… cuprita` once each; the
  `celestina-rs` crates need a manual `cargo clippy -p cuprita-core --all-targets -- -D warnings`.
- No smoke, no nest, no captures (author's rule 2026-12-17). Never register an agent on the real
  system or session bus in a test; bus tests use `celestina/src/tray/test_bus.rs` `PrivateBus` or
  the `AgentStarter` seam. Never touch blueman, `obex.service` or autostart.
- Copy: Spanish only in `celestina/src/copy.rs`, exactly the spec's §4.2, §4.4, §4.5; repository
  text English. Dark scheme only.
- No `unsafe`, no production `unwrap`/`expect`/`panic!`; bus input hostile and bounded (alias and
  file name through `clean_text`, name ≤ 255 bytes, UUID ≤ 36 ASCII); no alias, address, file name
  or UUID in the journal at `info` or above.
- Every new source file starts with a header comment (commit hook).

## Decisions taken in this plan

1. Parking replaces F2's instant cancel only for "another sheet / step / prompt in the way";
   "device not listed after hold" still cancels (spec §4.3).
2. The obex agent starts with the pairing agent (no duty), on the session bus.
3. Lock refusals are recorded in the shell, not the agent; the agent stays policy-free beyond the
   existing paired shortcut.
4. Cuprita keeps `PAIRING` marking in `cuprita-core::bluez` (`set_pairing`): it only matters to the
   process that pairs, which for the shell's own pairing is the shell.

## Review Focus

1. **Locked session with a step already open or parked:** answered no at lock, nothing shown after
   unlock except the notice. Tests: chunk 2 `lock_answers_open_and_parked_asks_no`,
   `a_push_while_locked_is_rejected_and_recorded`.
2. **A hostile file name** (`../../.bashrc`, `a/b`, 1 MB, control characters, empty): never a path,
   never outside the root, never overwriting. Tests: chunk 2 `sanitise_name_drops_paths_and_controls`,
   `move_never_overwrites`, `a_rejected_or_failed_transfer_is_never_moved`.
3. **Two devices at once** (a push during a pairing, a second push): the second is refused at once,
   the first answer reaches the first request. Tests: chunk 1
   `a_second_push_while_one_waits_is_rejected`; chunk 3 `a_parked_ask_is_replaced_only_by_a_withdrawal`.
4. **BlueZ withdraws a parked ask** (timeout) or the device cancels mid-transfer: parked ask cleared
   silently; partial file deleted and the failure notice posted. Tests: chunk 3
   `withdrawn_clears_a_parked_ask`; chunk 2 `cancel_mid_transfer_deletes_the_partial_file`.
5. **blueman still running:** `AlreadyExists` logged once, retried on owner change, no crash.
   Test: chunk 2 `obex_already_exists_degrades_once`.

## Deliveries and chunks

One delivery, one landing: `BT-1` = chunks .1–.4. Retiring blueman is the author's switch after VAL
(spec §7), not a landing.

An estimate by heuristic, not a measurement.

| Chunk | Depends on | Model | Reasoning | Why |
|---|---|---|---|---|
| BT-1.1 · cuprita-core: two request kinds, obex agent and transfer watch | — | Sonnet 5.5 | high | D-Bus objects and the slot discipline; effort before model |
| BT-1.2 · shell connectivity: mapping, obex worker, download move, lock records | .1 | Sonnet 5.5 | high | threads, file safety, lock rule |
| BT-1.3 · Island: three steps, parking, capsule, notices, copy | .2 | Sonnet 5.5 | medium | follows the existing pairing steps |
| BT-1.4 · Cuprita drops its agent | .1 | Sonnet 5.5 | medium | deletion with tests |
| BT-1.R · final review | all | Opus 5.5 | high | `/code-review`, up to two rounds, other model |

.4 runs beside .2/.3 (disjoint files). Before the review: `/simplify` in the session, `stop-slop` on
documents.

---

### Task 1 (BT-1.1): agent kinds and the obex agent in cuprita-core

**Files:**
- Modify: `celestina-rs/crates/cuprita-core/src/agent.rs` (variants, `presentation`, `from_tokens`),
  `src/bluez/agent.rs` (`request_authorization`, `authorize_service` ask when not `authorised`),
  `src/bluez/mod.rs` (export `obex`).
- Create: `celestina-rs/crates/cuprita-core/src/bluez/obex.rs`.

**Interfaces:**
- Produces: `AgentRequest::Authorize { device: String }`, `AgentRequest::Service { device: String,
  uuid: String }` (answered `Confirmed`/`Rejected`; anything else → `Rejected` for these two);
  `presentation()` kinds `"authorize"`, `"service"`.
- Produces: `pub struct PushRequest { pub transfer: String, pub device: String, pub name: String,
  pub size: Option<u64>, pub mime: Option<String> }`, `pub enum PushAnswer { Accept(String),
  Reject }`, `pub enum TransferNews { Progress { transferred: u64, size: Option<u64> }, Complete
  { filename: String }, Failed }`, `pub fn serve_obex_agent(requests: Sender<PushRequest>, answers:
  Receiver<PushAnswer>) -> Result<ObexHandle, BluetoothError>` (session bus, path
  `/org/celestina/obex/agent`, `RegisterAgent` on `/org/bluez/obex`; `AlreadyExists` →
  `BluetoothError::Busy`), `pub fn watch_transfer(transfer: &str, news: Sender<TransferNews>) ->
  Result<TransferWatch, BluetoothError>`, `pub fn cancel_transfer(transfer: &str) -> Result<(),
  BluetoothError>`. Device = `Session1.Destination` resolved to BlueZ `Alias` (else the address).

- [ ] **Step 1: failing tests** in `agent.rs`/`obex.rs` `#[cfg(test)]`:
  `unpaired_authorization_is_asked_and_confirmed_pairs`, `unpaired_service_is_asked_with_its_uuid`,
  `paired_service_is_not_asked`, `authorize_answer_other_than_yes_rejects`,
  `push_is_asked_with_name_and_size`, `a_second_push_while_one_waits_is_rejected`,
  `a_dropped_push_call_frees_the_slot`, `cancel_withdraws_the_waiting_push`,
  `transfer_status_maps_to_news` (`active`+`Transferred=1400000`,`Size=3200000` → `Progress`;
  `complete` → `Complete`; `error` → `Failed`). Bus tests on a private `dbus-daemon --session`
  with fake `org.bluez.obex` objects, as the agent's existing tests.
- [ ] **Step 2:** `cargo test --locked -p cuprita-core bluez::` → the new tests fail.
- [ ] **Step 3:** implement. Before writing `AuthorizePush`'s reply, read `obexd/src/manager.c`
  and `plugins/opp.c` at the installed BlueZ tag and note in the evidence whether a bare name lands
  in the root (spec §4.5); the shell builds the reply either way.
- [ ] **Step 4:** tests pass; `cargo check -p cuprita-core`.
- [ ] **Step 5:** commit `suite-maintenance: Ask BlueZ authorizations and incoming files through cuprita-core`.

### Task 2 (BT-1.2): the shell's connectivity side

**Files:**
- Modify: `celestina/src/connectivity/pairing.rs` (map `Authorize`, `Service` to `PairingAsk`;
  `PairingAnswer::{Yes, No}` answer them), `connectivity/mod.rs` (events, `answer_push`,
  `cancel_transfer`, start obex with the pairing agent).
- Create: `celestina/src/connectivity/obex.rs` (thread `celestina-obex`: starter seam like
  `AgentStarter`, register/retry on owner change, one transfer, news → events, move on complete).
- Create: `celestina-rs/crates/celestina-shell/src/bluetooth_files.rs` (pure: `sanitise_name`,
  `clash_name`, `ServiceName::from_uuid`, `FileKind::from_mime`, `format_size`, `LockRecords`).
- Modify: `celestina/src/app.rs` (lock verdict answers open/parked asks and new asks no, records,
  unlock notices).

**Interfaces:**
- Consumes: Task 1.
- Produces: `PairingAsk::Authorize(BtAddress)`, `PairingAsk::Service { device: BtAddress, service:
  ServiceName, uuid: String }`, `PairingAsk::Push(PushAsk)` with `pub struct PushAsk { pub device:
  BtAddress, pub alias: String, pub name: String, pub size: Option<u64>, pub kind: FileKind }`;
  `ConnectivityEvent::{Transfer(TransferState), TransferDone { name: String, size: u64, path:
  PathBuf }, TransferFailed { name: String, by_device: bool }, ObexUnavailable}`;
  `ConnectivityHandle::answer_push(&self, device: &BtAddress, accept: bool)`,
  `ConnectivityHandle::cancel_transfer(&self)`; `LockRecords::{push(&mut self, alias: &str, what:
  Refused), drain(&mut self) -> Vec<String>}` (cap 5 + `"y {n} más"`).
- Pure rules: `sanitise_name("../../.bashrc") == "bashrc"`, `sanitise_name("a/b") == "b"`,
  `sanitise_name("") == "archivo"`, controls removed, ≤ 255 bytes on a char boundary;
  `clash_name("foto.jpg", 1) == "foto (1).jpg"`; `format_size(3_200_000) == "3,2 MB"`;
  `ServiceName::from_uuid("0000110d-0000-1000-8000-00805f9b34fb") == ServiceName::Audio` (table in
  spec §4.2); `FileKind::from_mime("image/jpeg") == FileKind::Image`.

- [ ] **Step 1: failing tests:** the pure rules above in `bluetooth_files.rs`;
  `celestina/src/connectivity/obex.rs`: `accept_replies_the_sanitised_name`,
  `complete_moves_into_downloads`, `move_never_overwrites`,
  `cancel_mid_transfer_deletes_the_partial_file`, `a_rejected_or_failed_transfer_is_never_moved`,
  `obex_already_exists_degrades_once`; `pairing.rs`: `authorize_becomes_an_ask`,
  `service_becomes_an_ask_with_its_name`; app: `lock_answers_open_and_parked_asks_no`,
  `a_push_while_locked_is_rejected_and_recorded`, `unlock_posts_one_notice_per_record`.
- [ ] **Step 2:** fail. **Step 3:** implement (download dir from `XDG_DOWNLOAD_DIR` via
  `celestina_core` if it has the lookup, else `user-dirs.dirs` parse; fallback `~/Downloads`;
  cross-device move = copy to a temp name in the target dir, `fsync`, rename, delete the source).
- [ ] **Step 4:** pass. **Step 5:** commit `suite-maintenance: Receive Bluetooth files and refuse asks while locked in the shell`.

### Task 3 (BT-1.3): steps, parking, capsule and notices

**Files:**
- Modify: `celestina/src/island/page_sheets.rs` (`SheetStep::{Authorize, Service, Push,
  Withdrawn}`, parking instead of the instant cancel per decision 1, unpark on sheet close / prompt
  end / piece press), `island/pages/steps.rs` (the three steps and the 1.5 s withdrawn line, file row
  wrapping), `island/pages/bluetooth.rs` (transfer row with `Cancelar`), the Island capsule for a
  transfer beside the phone capsule (PHONE-BAR-1 pattern), the Bluetooth piece's pulse while parked,
  `celestina/src/copy.rs` (every string of spec §4.2/§4.4/§4.5), `app.rs` (`NoticeSource::Bluetooth`
  notices and their `"Abrir"` / `"Mostrar en la carpeta"` through the storage notice's open path).
- Modify: `celestina-rs/crates/celestina-shell/src/notifications.rs` (`NoticeSource::Bluetooth`).

**Interfaces:** consumes Task 2's events and handle calls. Produces nothing for later tasks.

- [ ] **Step 1: failing tests:** `push_step_focuses_reject`, `escape_on_push_rejects`,
  `authorize_step_answers_yes_on_emparejar`, `service_step_shows_name_and_uuid`,
  `a_long_file_name_wraps_and_is_not_cut`, `an_ask_behind_another_sheet_is_parked_and_pulses`,
  `closing_the_other_sheet_shows_the_parked_step`, `withdrawn_clears_a_parked_ask`,
  `a_parked_ask_is_replaced_only_by_a_withdrawal`, `withdrawn_shows_the_line_then_the_list`,
  `transfer_capsule_shows_name_and_progress`, `done_notice_has_open_and_show_in_folder`,
  `copy_matches_the_spec` (every new `copy.rs` string equals the spec's text).
- [ ] **Step 2:** fail. **Step 3:** implement. **Step 4:** pass.
- [ ] **Step 5:** commit `suite-maintenance: Ask Bluetooth authorizations and incoming files in the Island's sheet`.

### Task 4 (BT-1.4): Cuprita drops its agent

**Files:**
- Modify: `cuprita/src/bluetooth/worker.rs` (no `start_agent`, no `want.agent`), the window's code
  dialog and its copy (`cuprita/src/copy.rs` `PAIR_*`, `PIN_PLACEHOLDER` if unused), `cuprita/src/bluetooth/tests.rs`
  and `cuprita/src/tests.rs` (agent tests removed or turned into "no agent is registered").

- [ ] **Step 1: failing test** `opening_the_window_registers_no_agent` (fake rebuilder records no
  agent part); `pairing_row_says_emparejando_until_pair_returns`.
- [ ] **Step 2:** fail. **Step 3:** delete the wiring and dialog. **Step 4:** pass;
  `cd cuprita && cargo check`.
- [ ] **Step 5:** commit `suite-maintenance: Leave pairing codes to the shell's Bluetooth sheet in Cuprita`.

### Close (session, not a chunk)

- `cargo fmt`; `session-checks.py` for the three projects once; manual clippy for `cuprita-core`.
- `/simplify`, `stop-slop` on documents.
- Documents: `celestina/README.md` and `STATUS.md` (files over Bluetooth), `cuprita/README.md`
  (pairing codes come from the shell), `VALIDATION.md` row below (suite root), evidence
  `docs/evidence/2026-12-XX-bt-1.md` (model and effort per chunk, review rounds and defects, runs of
  the battery, the obexd bare-name finding, "no smoke: author's rule", what stays unseen), the ledger
  row.
- BT-1.R `/code-review` (Opus 5.5 high), up to two rounds; then the landing command.

**Ledger row** intended change: "Ask every Bluetooth question in the Island's Bluetooth sheet:
pairing without a code and services of unpaired devices become steps, incoming files over OBEX are
a step with progress in the Island and land in Descargas, asks behind another sheet wait their turn,
nothing is asked while locked and a notice says what was refused, and Cuprita leaves its pairing
codes to the shell (the author's request of 2026-12-25; preview version 2, step A, P1, approved
2026-12-25; design `docs/superpowers/specs/2026-12-25-bluetooth-agent-design.md`; plan
`docs/superpowers/plans/2026-12-25-bluetooth-agent-plan.md`)". VAL: `VAL-BT-1`.

**VALIDATION.md row:**

```markdown
## VAL-BT-1 — Bluetooth asks and files in the Island

- **Status:** pending
- **Related implementation:** BT-1
- **Requires:** the deployed shell and Cuprita after BT-1; blueman stopped
  (`systemctl --user stop app-blueman@autostart.service`), then the shell restarted; a phone
- **Procedure:** (1) Pair the phone from the phone with Cuprita closed. (2) Send a photo from the
  phone; accept. (3) Send another; reject. (4) Send a large file and cancel it on the phone midway.
  (5) Lock the session and send a photo; unlock. (6) Open the network sheet and send a photo.
  (7) Pair a device from Cuprita
- **Pass condition:** (1) the sheet opens by itself with the code; "Sí, coincide" pairs. (2) the
  Island shows the name and a ring; "Archivo recibido" appears; the photo is in `~/Descargas`.
  (3) nothing is written. (4) "No se recibió …"; no partial file in `~/Descargas` or
  `~/.cache/obexd`. (5) nothing over the lock; after unlock "Mientras estaba bloqueado …".
  (6) the Bluetooth piece pulses; the step shows when the network sheet closes. (7) the code shows
  in the sheet over Cuprita, not in Cuprita's window
- **Result:** not run
- **Evidence:** none
```

## What stays unseen before the author's live check

Real phone pairing and pushes, the capsule and pulse on DP-1 at scale 1.5, a transfer across file
systems, blueman winning at login before it is retired.
