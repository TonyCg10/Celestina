# Celestina network and Bluetooth sheets — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The shell's network and Bluetooth sheets do everything the author uses `nm-applet` and `blueman` for, so both can be removed.

**Architecture:** The closed `Action` list of `celestina-shell` grows; the two connectivity lanes call more of `cuprita-core`, which gains four NetworkManager functions; a secret travels beside a checked step, never inside it; both sheets show a list or one step (preview variant B). Each service is delivered as a piece unit (logic, views, tests; shared files untouched) and an assembly unit (Island wiring).

**Tech stack:** Rust (toolchain pinned by `celestina/rust-toolchain.toml`), `zbus` blocking, `taffy` views of `celestina-ui`, `zeroize`.

**Spec:** [the design](../specs/2026-12-01-celestina-network-bluetooth-design.md), approved by the author on 2026-12-01 together with this plan and its model table. **Preview (variant B approved 2026-12-01):** <https://claude.ai/artifact/1oJ6pMZmT7WV5ZiG3vNdHv> (private), source outside the repository at `previews/2026-11-30-red-bluetooth/template.html` beside the checkout. Sizes, texts and states of every view come from that file.

**Amendment 1 (approved 2026-12-03, preview version 2):** [a row click opens its card](../specs/2026-12-03-celestina-network-bluetooth-amendment-1.md). It overrides this plan where they disagree. Task 5.1 carries its network half; Task 6.3 and unit 7 carry its Bluetooth half.

## Global constraints

- Never touch the author's real NetworkManager or BlueZ: no `nmcli` that changes anything, no pairing, no disconnecting. Writes go to fakes only. Nests only through `celestina/scripts/dev-session.sh --own-bus` under `env -i`, with `CELESTINA_DDC=0 CELESTINA_BACKLIGHT=0`.
- Never `celestina` or `niri msg` against the live session; never `pkill -f "niri -c"`; never two smokes or two landings at once (`pgrep -af land-unit.py` first).
- Fast lane (author, 2026-11-30): in session only `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and the tests of the touched module; one smoke, the landing's; no nest unless a change could break something the author would not see; evidence short.
- Worktrees with `scripts/worktree.sh open` and its shared cache; no private target under `~/.cache`.
- Landing and pushing only with the author's direct permission in the session's chat. Assembly units land one at a time in the coordinator's queue (greeter, weather, this, search, capture); rebase when another lands first.
- Piece units do not edit `celestina/src/app.rs`, `command.rs` or `pieces/mod.rs`; `copy.rs` takes additions only.
- Repository text is English; product copy is Spanish and only in `celestina/src/copy.rs`. Shell is dark only, no tooltips.
- A password never appears in a log, a `Debug` output, an argument, an environment variable or a file. `celestina/crates/celestina-ui/src/secret.rs` is not edited; if a task finds it must be, stop and tell the author (the unit becomes sensitive).
- No journal line of connectivity code carries a network or device name, an id, an address or bus text.
- Subagents: prompts start with "Responde en modo caveman: frases cortas, sin relleno"; they always say what they did not do or could not check; no `effort` set.
- Before review: `/simplify` on the code and `stop-slop` on documents. Review with `/code-review` by a model other than the implementer's.

## Units, order and ids

| # | Id | Prefix | Delivers | Review rounds |
|---|---|---|---|---|
| 1 | `CEL-TRACKS-DOCS-24` | as that plan's rows say | the spec and this plan in `docs/superpowers/` | 1 |
| 2 | `CUP-NM-SHELL` (Cuprita's plan `nm-shell`, checkpoint `CUP-3`) | `cuprita:` | hidden join, rejoin, connectivity, scan | 2 |
| 3 | `STYLE-ICONS-5` | as `STYLE-ICONS-4` | `plane.svg` | 1 |
| 4 | `CEL-I-024` | `celestina:` milestone | network piece | 3 |
| 5 | `CEL-I-025` | `celestina:` milestone | network assembly | 3 |
| 6 | `CEL-I-026` | `celestina:` milestone | Bluetooth piece | 2 |
| 7 | `CEL-I-027` | `celestina:` milestone | Bluetooth assembly | 2 |

Units 2 and 3 are independent of each other. Unit 4 needs 2 and 3 (its list draws `plane`). Unit 6 needs 4 (`steps.rs`). Units 5 and 7 need their piece and wait for the queue; 7 lands after 5.

## Review focus

1. A saved network whose password changed: the row must offer the password step, not fail for ever with `NeedsSecret` (Task 4.3 test `a_wrong_secret_on_a_saved_row_reopens_the_step`).
2. The sheet closes or the step is left while a password is typed: the `Secret` must be cleared (Task 5.1 test `leaving_the_step_clears_the_secret`).
3. A network vanishes from the scan while its step is open: submit is refused with `REFUSED_UNKNOWN` and the step returns to the list (Task 4.5 test `a_step_for_a_row_that_vanished_goes_back`).
4. BlueZ withdraws a pairing (`AgentRequest::Cancel`) while its step is shown: the step closes with no answer sent (Task 6.2 test `a_withdrawn_request_closes_its_step`).
5. Another agent already holds BlueZ's default (blueman still running): registering fails, pairing rows say so, nothing else breaks (Task 6.2 test `a_refused_registration_degrades_pairing_only`).

---

## Unit 2 — `cuprita-core`: NetworkManager additions

**Files:** modify `celestina-rs/crates/cuprita-core/src/{network.rs,model.rs,fake.rs}`, `src/nm/mod.rs`, `src/nm/join.rs`; Cuprita's own consumers compile unchanged (new trait methods get default bodies returning `NetworkError::Failed`, except in `NmNetwork` and `FakeNetwork`).

**Produces:**

```rust
// model.rs
pub enum Connectivity { Unknown, None, Portal, Limited, Full }   // NM 0,1,2,3,4
pub struct NetworkSnapshot { /* existing */ pub connectivity: Connectivity, pub scanning: bool, pub portal_uri: Option<String>,
    pub join_failures: Vec<(String, JoinFailure)> }      // row id -> why its last join failed
impl NetworkSnapshot { pub fn join_failure(&self, id: &str) -> Option<JoinFailure>; }
// network.rs, trait Network
fn connect_hidden(&mut self, ssid: &str, password: Option<&str>) -> Result<(), NetworkError>;
fn rejoin(&mut self, id: &str, password: &str) -> Result<(), NetworkError>;
fn scan(&mut self) -> Result<(), NetworkError>;
// model.rs; the row struct `Network` keeps its fields, so the shell's literals compile unchanged
pub enum JoinFailure { Secret, Other }          // Secret: active-connection reason NO_SECRETS (9) or LOGIN_FAILED (10)
```

### Task 2.1: model and fake

- [ ] Test in `fake.rs`: `FakeNetwork::scripted()` reports `Connectivity::Full`, `scanning == false`; `connect_hidden("Trastero", Some("x"))` adds a connected known row named `Trastero`; `rejoin` of an unknown id is `NotFound`; `scan` sets `scanning`.
- [ ] Implement the model fields and the fake.
- [ ] `cargo test -p cuprita-core --locked` from `celestina-rs/`: PASS. Commit.

### Task 2.2: the NetworkManager client

- [ ] Unit tests in `nm/mod.rs` for the pure parts: `connectivity_of(u32)`; `hidden_settings(ssid, password)` contains `802-11-wireless.hidden = true` and `key-mgmt = wpa-psk` only with a password; `join_failure(reason: u32) -> JoinFailure` maps 9 and 10 to `Secret`.
- [ ] Implement: `snapshot` reads `Connectivity` and `ConnectivityCheckUri` from the manager and `LastScan`-based scanning from the Wi-Fi device (`scanning` is true for 10 s after `scan` returned Ok); `connect_hidden` is `AddAndActivateConnection2` with `"/"` as the access point and `persist: volatile`, followed like any join; `rejoin` deletes the saved profile then calls the unsaved path; `scan` calls `RequestScan({})` and tolerates `NotAllowed`; the follower records `JoinFailure` beside the failed SSID.
- [ ] `cargo fmt`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test -p cuprita-core --locked`: PASS. Commit.

Not checked by this unit: the real NetworkManager. The author's live check of unit 5 covers it.

## Unit 3 — `STYLE-ICONS-5`

- [ ] Add `celestina-style/icons/plane.svg`: Lucide `plane`, in the head format of `wifi.svg` (24 × 24, stroke `#fff`, width 2.5). Path data is in the preview's `template.html` (`IC.plane`).
- [ ] Run the style guard the previous icon unit ran (see `STYLE-ICONS-4`'s evidence). Commit.

## Unit 4 — `CEL-I-024`: network piece

### Task 4.1: ADR 0029

- [ ] Write `celestina/docs/decisions/0029-connectivity-secrets-travel-beside-the-action.md` (`proposed`) from the spec's "Approaches", "Secret path" and non-goals; mark 0019 superseded, note in 0018 that 0029 amends its action list, and update `README.md`'s table. Run `stop-slop`. Commit.

### Task 4.2: domain (`celestina-rs/crates/celestina-shell/src/connectivity.rs`)

**Produces** (names later tasks use):

```rust
pub enum Connectivity { Unknown, None, Portal, Limited, Full }
impl NetSection { pub fn airplane(&self) -> bool; pub fn connectivity(&self) -> Connectivity; pub fn scanning(&self) -> bool;
    pub fn portal_uri(&self) -> Option<&str>; }
pub enum Action { /* existing, JoinSaved renamed */ Join(RowId), JoinSecret(RowId), JoinHidden, Forget(RowId),
    SetVpn(RowId, bool), SetAirplane(bool), Scan(Section), Pair(BtAddress), CancelPair(BtAddress), ForgetDevice(BtAddress) }
pub enum Step { /* mirrors the new actions */ }
pub enum Failure { /* existing */ WrongSecret }
pub enum Expected { /* existing */ NetForgotten(RowId), Airplane(bool), BtPaired(BtAddress), BtForgotten(BtAddress) }
```

- [ ] Tests, one per row of the spec's action table, both ways. Pinned cases: `Join` of an unsaved passphrase row is `Refusal::NeedsSecretClass`; `JoinSecret` of an open, enterprise or WEP row is `Refusal::KindNotAllowed`; `Forget` of an unsaved row is `NotKnown`; `SetVpn` of a Wi-Fi row is `KindNotAllowed`; `Scan(Section::Network)` with Wi-Fi off is `WifiDisabled`; `Pair` of a paired row and `ForgetDevice` of an unpaired one are refused (`NotPaired` reused for the second, new `Refusal::AlreadyPaired` for the first).
- [ ] Implement. Rewrite the doc comments of `Refusal::KindNotAllowed` (no longer VPN only) and `Refusal::NeedsSecretClass` (now: the row needs a secret the action does not bring) to their new meanings. The Bluetooth variants are added here so unit 6 does not reopen this file's enums.
- [ ] `cargo test -p celestina-shell --locked connectivity` from `celestina-rs/`: PASS. Commit.

### Task 4.3: the lane and the secret (`celestina/src/connectivity/`)

**Files:** create `secret_join.rs`; modify `network.rs`, `mod.rs`, `state.rs`, `celestina/Cargo.toml` (the `zeroize` dependency, justified beside it); test guard `celestina/tests/connectivity_secret_guard.rs`.

**Produces:**

```rust
// secret_join.rs — no Debug, Clone, Display or Serialize; no tracing call in this file
pub enum JoinTarget { Row(RowId), Hidden(HiddenName) }      // HiddenName: clean_text'd, 1..=32 bytes
pub struct SecretJoin { target: JoinTarget, secret: Option<celestina_ui::Secret> }
impl SecretJoin { pub fn new(target: JoinTarget, secret: Option<Secret>) -> Self;
    pub(super) fn with_password<R>(&self, f: impl FnOnce(&JoinTarget, Option<&str>) -> R) -> R; }
// mod.rs
impl ConnectivityHandle { pub fn send_secret(&self, join: SecretJoin) -> Result<(), RequestError>; }
```

`with_password` writes the secret with `Secret::write_line_to` into a `Zeroizing<Vec<u8>>`, drops the trailing newline, and lends it as `&str`. The network lane's queue item becomes `enum Request { Action(Action), Secret(SecretJoin) }`; the Bluetooth lane keeps `Action`.

- [ ] Tests in `network.rs` with the recording fake (extend `NetCall` with `ConnectHidden`, `Rejoin`, `Forget`, `Scan`, `SetVpn`, and let `Connect` record only *whether* a password came): `a_secret_join_forwards_its_password_once`; `a_saved_row_with_a_secret_rejoins`; `a_hidden_join_reaches_connect_hidden`; `a_refused_secret_join_never_reaches_the_client`; `a_wrong_secret_on_a_saved_row_reopens_the_step` (a row whose `join_failure` is `JoinFailure::Secret` resolves `Failure::WrongSecret`); `airplane_turns_wifi_off_and_remembers_it`; `forget_confirms_when_the_row_stops_being_known`.
- [ ] Guard test: read `secret_join.rs` and assert it holds none of `derive(Debug`, `derive(Clone`, `tracing::`, `impl std::fmt`.
- [ ] Implement. Airplane: `SetAirplane(true)` records `(wifi_enabled)` and calls `set_wifi_enabled(false)`; the Bluetooth half is posted by `forward` as `SetBluetoothPowered(false)` to the other lane, and `state.rs` holds `airplane: Option<Remembered>`; `SetAirplane(false)` restores both. `NetSection::airplane` is `state`'s flag.
- [ ] `cargo test -p celestina --locked connectivity`: PASS. Commit.

### Task 4.4: the fake bus (`celestina/crates/celestina-fake-system/src/lib.rs`)

- [ ] Serve `AddAndActivateConnection2` (records `nm:AddAndActivate(hidden=…,secret=yes|no)`, never the value), `Settings.Connection.Delete`, `RequestScan`, the `Connectivity` and `ConnectivityCheckUri` properties, and `set_connectivity(u32)`. Test each through `Calls`.
- [ ] One end-to-end test in `connectivity/mod.rs` beside `power_requests_reach_the_power_worker…`: a `SecretJoin` through `NmNetwork` on the fake bus records `secret=yes`. Commit.

### Task 4.5: step model and views (`celestina/src/island/pages/`)

**Files:** create `steps.rs`; modify `network.rs`, `rows.rs`, `mod.rs` (register the module, add `step: Option<&SheetStep>` to `PageCx`, defaulting to `None` at every construction site), `celestina/src/copy.rs` (additions).

**Produces:**

```rust
// steps.rs
pub enum SheetStep { Password { row: RowId, wrong: bool }, Hidden, NetDetail(RowId),   // not the domain's checked `Step`
    Confirm { device: BtAddress, passkey: u32 }, Passkey { device: BtAddress, passkey: u32 },
    Pin(BtAddress), DeviceDetail(BtAddress) }
pub enum StepFocus { Field(u8), Primary, Secondary, Back }
pub struct StepModel<'a> { pub step: &'a SheetStep, pub focus: StepFocus, pub secret: SecretFieldState, pub name: &'a str }
pub enum StepAsk { Back, Submit, Leave(RowId), Forget(RowId), Disconnect(BtAddress), ForgetDevice(BtAddress), Yes, No }
pub fn view(theme: &Theme, state: &ConnectivityState, model: &StepModel<'_>) -> Option<View>;   // None: the row vanished
pub fn ask_for(model: &StepModel<'_>, key: Key) -> Option<StepAsk>;
pub fn opens(state: &ConnectivityState, key: Key) -> Option<SheetStep>;     // a list node that opens a step
```

Amendment 1 adds `StepAsk::{Join, SetVpn}` and `DetailParts` fields (Task 5.1), and `StepAsk::{Connect, Pair}` with `DeviceParts` (Task 6.3).

- [ ] View tests in `network.rs` and `steps.rs`, one per network state of the preview (`NS` in `template.html`): texts shown, which nodes are interactive, `wants` height. Pinned: the password field reuses the polkit field's metrics (height `theme.top_bar`, radius half of it, `Role::ControlFill`, twelve dots of 8); section labels are `type_scale.mini` uppercase `Role::TextFaint`, 28 high; the portal notice is drawn only for `Connectivity::Portal` with a non-empty URI; a VPN row's trailing is a switch (superseded by amendment 1: its state word); `a_step_for_a_row_that_vanished_goes_back` (`view` is `None`).
- [ ] Implement the list (sections "Conectadas" and "Disponibles", airplane row with icon `plane`, scan control `view-refresh`, hidden row `plus`, `Ajustes avanzados…` with icon `settings`) and the three network steps. A row's chevron is its own node `net-more:<id>` (superseded by amendment 1: the whole row opens its card). With `cx.step == None` the page draws the list; until unit 5 nothing sets a step, so step-opening nodes are drawn and inert.
- [ ] Copy: every Spanish string of the preview's network half, named `NET_*` and `STEP_*`; remove nothing.
- [ ] `cargo test -p celestina --locked island::pages`: PASS. `/simplify`. Commit.

### Task 4.6: close the unit

- [ ] `bash scripts/check-architecture-contract.sh`, fmt, clippy `--workspace`. Ledger row and evidence (`docs/evidence/`, links the preview and its approval date). Review rounds: up to 3.

## Unit 5 — `CEL-I-025`: network assembly

### Task 5.1: Island step state

**Files:** `celestina/src/island/{mod.rs,page_sheets.rs}`, `celestina/src/app.rs`, `celestina/src/pieces/network.rs`.

- [ ] Tests in `island`: `a_click_on_an_unsaved_protected_row_opens_its_step`; `typing_goes_to_the_secret_field_only` (no other node sees the key); `enter_submits_and_empties_the_field` (the Island emits `IslandAction::SecretJoin`, its field state is `Empty`); `escape_goes_back_one_level_then_closes`; `leaving_the_step_clears_the_secret` (back, sheet closed, output gone, another sheet opened); `a_wrong_secret_reopens_the_step_with_its_reason`.
- [ ] Amendment 1, network half: a click or Enter on any network row opens its card (`NetDetail`) or, for an unsaved passphrase Wi-Fi row, the password step; it never sends an action. `more_key` and `Trailing::TextMore` go if nothing else uses them; a VPN row loses its switch for its state word. `DetailParts` gains `join: bool` and `vpn: Option<bool>`; `StepAsk` gains `Join(RowId)` and `SetVpn(RowId, bool)`; the open unsaved row's card shows the warning line. Tests that pinned a row click to `Join`/`Leave`/`SetVpn` are rewritten to pin the card and its primary button.
- [ ] Implement: `net_step: Option<SheetStep>`, a `Secret`, a `SecretField` and a plain `Field` (hidden name) owned by the Island beside `month_offset`; `PageCx.step` filled from it; keys routed as the polkit state routes them (`polkit/state.rs`); the sheet's subtitle shows the back control and the step's title while a step is open.
- [ ] `app.rs`: `IslandAction::SecretJoin(SecretJoin)` → `ConnectivityHandle::send_secret`; the portal control spawns `xdg-open <uri>` through `launcher::spawn::spawn_program`, the URI taken from the section, never from a view.
- [ ] `pieces/network.rs`: glyph `globe` for `Connectivity::Portal`, `plane` for airplane; tests beside the existing glance tests.
- [ ] Opening the network sheet sends `Action::Scan(Section::Network)`.

### Task 5.2: close

- [ ] Remove copy no view uses any more (`NET_CONFIGURE_ELSEWHERE`, `REFUSED_NOT_KNOWN`, `FAIL_NEEDS_SECRET`'s nm-applet wording). `VALIDATION.md`: row `VAL-CEL-I-025` (join with a real password, a wrong one, hidden, forget, portal, airplane). fmt, clippy, tests of `island` and `connectivity`. Evidence. Up to 3 rounds. The landing runs the smoke.

## Unit 6 — `CEL-I-026`: Bluetooth piece

### Task 6.1: lane (`celestina/src/connectivity/bluetooth.rs`)

- [ ] Tests with the recording fake: `pair_runs_off_the_lane_and_confirms_by_observation` (the lane still answers a `Refresh` while `pair` blocks); `forget_confirms_when_the_row_is_gone`; `a_scan_stops_after_its_limit` (60 s, clock injected through `Timing`); `cancel_pair_reaches_cancel_pairing`.
- [ ] Implement `Pair` on a named thread (`celestina-bt-pair`) whose result returns through a channel the lane drains into `observed`; `Scan(Section::Bluetooth)` starts discovery and arms the limit; `ForgetDevice`; `CancelPair` (through an injected `Box<dyn Fn(&str) -> Result<(), BluetoothError>>`, production `cuprita_core::bluez::cancel_pairing`).

### Task 6.2: the agent (`celestina/src/connectivity/pairing.rs`)

**Produces:**

```rust
pub enum PairingAsk { Confirm { device: BtAddress, passkey: u32 }, Passkey { device: BtAddress, passkey: u32 }, Pin(BtAddress), Withdrawn }
pub enum PairingAnswer { Yes, No, Pin(String), Cancel }                 // Pin: 1..=16 bytes, ASCII digits and letters
pub type AgentStarter = Box<dyn FnMut(Sender<AgentRequest>, Receiver<AgentAnswer>) -> Result<Box<dyn Send>, BluetoothError> + Send>;
pub struct Pairing { /* … */ }
impl Pairing { pub fn start(starter: AgentStarter, devices: Devices, publish: Publish, shutdown: &Arc<AtomicBool>) -> Self;
    pub fn answer(&self, device: &BtAddress, answer: PairingAnswer); }   // an answer for another device is dropped
// mod.rs
ConnectivityEvent::Pairing(PairingAsk), ConnectivityEvent::PairingUnavailable
impl ConnectivityHandle { pub fn start_pairing(&self, starter: AgentStarter);   // unit 6 never calls it; unit 7 does, from app.rs
    pub fn answer_pairing(&self, device: &BtAddress, answer: PairingAnswer); }
```

`cuprita_core`'s `AgentRequest` names a device by its BlueZ alias, not its path, so `Devices` keeps the Bluetooth lane's rows and resolves the alias to a listed `BtAddress`; a request no row names is answered `Cancelled` after a short wait.

- [ ] Tests with a fake starter: each `AgentRequest` becomes its `PairingAsk` (the device resolved to a listed `BtAddress`; one no row names is answered `Cancelled` and published nowhere); `a_withdrawn_request_closes_its_step`; `a_refused_registration_degrades_pairing_only`; an answer with no request waiting is dropped.
- [ ] Implement; production starter is `cuprita_core::bluez::serve_agent`. Fake bus: serve `org.bluez.AgentManager1` (`RegisterAgent`, `RequestDefaultAgent` recorded) and a `script_pairing(passkey)` that calls the registered agent's `RequestConfirmation` when `Pair` arrives; one end-to-end test.

### Task 6.3: views (`island/pages/bluetooth.rs`, `steps.rs`, `copy.rs`)

- [ ] View tests, one per Bluetooth state of the preview (`BS`, version 2). Pinned: the passkey is drawn as two groups of three digits, zero padded, 30 px semibold tabular; battery shows for any paired row that reports one; "Cerca" lists unpaired rows with no state word; no device row carries an action; a device row opens its card.
- [ ] Implement the list and the four Bluetooth steps on `steps.rs`. `DeviceDetail` is the card of every device row: `Desconectar` (`StepAsk::Disconnect`) or `Conectar` (`StepAsk::Connect`) and `Olvidar dispositivo` (`StepAsk::ForgetDevice`) for a paired device, `Emparejar` (`StepAsk::Pair`) for a nearby one; a button is drawn only when `validate` accepts its action. Copy additions `BT_*`, `STEP_*`.
- [ ] The `Editar…` row stays until unit 7 removes it: until the cards are wired, it is the way to pair.
- [ ] Close as Task 4.6. Up to 2 rounds.

## Unit 7 — `CEL-I-027`: Bluetooth assembly

- [ ] First step: find how the shell posts a notification of its own with an action (`rg "fn .*notify" celestina/src/notifications celestina/src/app.rs`). If there is no such path, the incoming-pairing fallback is: the Bluetooth sheet opens by itself on the focused output. Record which was built in the evidence.
- [ ] Tests in `island`: a `Pairing` event with the sheet open shows its step; `Yes`/`No`/PIN submit reach `answer_pairing`; `Withdrawn` returns to the list; closing the sheet during a request answers `Cancel`.
- [ ] Tests in `island` for Amendment 1: a click on a device row opens its card; the card's buttons reach `ConnectDevice`, `DisconnectDevice`, `Pair` and `ForgetDevice`; no row click sends any of them.
- [ ] Implement `bt_step` in the Island as unit 5 did; `app.rs` routes `IslandAction::Pairing(PairingAnswer)` and calls `ConnectivityHandle::start_pairing` with the production agent (unit 6 never starts it); opening the sheet sends `Action::Scan(Section::Bluetooth)`.
- [ ] Remove `Editor::Bluetooth`, its row, `EDITOR_BLUETOOTH_MISSING`, `EDIT_BLUETOOTH_DETAIL`, `BT_PAIR_ELSEWHERE` and the `blueman-manager` branch of `connectivity/editor.rs`. Amend ADR 0029 if the fallback was built.
- [ ] `VALIDATION.md`: row `VAL-CEL-I-027` (search, pair a phone, pair a keyboard, forget, battery, a pairing started from the device). fmt, clippy, tests. Evidence. Up to 2 rounds. Landing runs the smoke.

## Out of scope, as a list

VPN creation and VPNs with a prompt, enterprise and WEP networks, static addressing, hotspot, showing the password, Bluetooth file transfer, audio profile choice, trust and block switches, several adapters, a NetworkManager secret agent.
