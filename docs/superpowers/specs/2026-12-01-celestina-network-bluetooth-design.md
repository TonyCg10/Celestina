# Celestina: complete network and Bluetooth sheets — design

- **Date:** 2026-12-01
- **Status:** approved by the author on 2026-12-01
- **Units:** `CEL-I-024` to `CEL-I-027` (reserved by the coordinator), plus `STYLE-ICONS-5` (the icon), `CEL-TRACKS-DOCS-24` (this document) and one
  `cuprita-core` unit whose id is not assigned yet
- **Approved preview:** <https://claude.ai/artifact/1oJ6pMZmT7WV5ZiG3vNdHv>
  (private; its source is not tracked); the author chose variant B,
  "a step inside the sheet", on 2026-12-01
- **Plan:** [the implementation plan](../plans/2026-12-01-celestina-network-bluetooth-plan.md)

## Intent

The author keeps `nm-applet` and `blueman` hidden in the tray because the
shell's network and Bluetooth sheets only list and toggle. The author's words:
"hay que expandir y mejorar, ciertamente el actual solo lista mis redes, para
no tener que ir a nm applet o blueman, todo en mi shell". Done means the
author can remove both programs and lose nothing they use.

## Goals

Network:

1. Join a Wi-Fi network that is not saved, with its password.
2. Enter the password again when a saved network's password no longer works.
3. Join a hidden network by name.
4. Forget a saved network.
5. Wired links shown and switched like Wi-Fi ones.
6. Configured VPNs raised and lowered from their card (amendment 1).
7. A captive-portal notice with a control that opens the login page.
8. Airplane mode.
9. A state word and a failure sentence for every request.

Bluetooth:

1. Search for nearby devices while the sheet is open.
2. Pair: confirm a passkey, show a passkey to type, take a PIN.
3. Connect and disconnect (exists), forget.
4. Battery of a device when BlueZ reports it (exists for connected devices;
   also shown for paired ones that report it).
5. Answer a pairing a device starts while the sheet is closed.

## Non-goals

- Creating or editing VPNs; VPNs that ask for a password on every start.
- Enterprise (802.1X) and WEP networks.
- Static addresses, DNS, proxy, MAC settings.
- Hotspot and connection sharing.
- Showing the typed password.
- Bluetooth file transfer, audio profile choice, trust and block switches.
- Several adapters: the first adapter is the adapter, as today.

`Ajustes avanzados…` on the network sheet keeps starting
`nm-connection-editor` for the first three. The Bluetooth sheet loses its
`Editar…` row: nothing it offered is left outside the sheet.

## Anti-goals

- A password in a log line, a `Debug` output, a process argument, an
  environment variable, a file the shell writes or a D-Bus message other than
  the one NetworkManager needs.
- A test or a session that changes the author's real NetworkManager or BlueZ.
- A second dismissal or focus policy: the steps live in the sheets that exist.

## Constraints

- ADR 0018 and 0019 (both `proposed`) forbid everything above. Each names this
  request as its "revisit when". A new ADR 0029 supersedes 0019 and amends
  0018; it is written `proposed` and lands with `CEL-I-024`.
- The shell is dark only, shows no tooltips, and a menu hangs from its piece.
- Product copy is Spanish and lives in `celestina/src/copy.rs`.
- `celestina/crates/celestina-ui/src/secret.rs` is a sensitive path. The
  design does not change it (see "Secret path").
- `celestina-rs/crates/cuprita-core` belongs to the Cuprita project
  (`docs/projects.toml`: prefix `cuprita-core`). A change there is its own
  unit under Cuprita's plan and rebuilds Cuprita at landing.
- Five sessions work at once. The piece units stay out of
  `celestina/src/app.rs`, `command.rs` and `pieces/mod.rs`; `copy.rs` takes
  additions only. The assembly units touch the shared files and land one at a
  time in the coordinator's queue.

## What exists

- `cuprita-core` already has `Network::connect(id, Some(password))` (one
  `AddAndActivateConnection2` call with the passphrase inside, the profile
  volatile until the join succeeds), `forget`, `set_vpn_active`,
  `set_airplane` (Wi-Fi only), `Bluetooth::pair` (pairs, then trusts),
  `set_discovering`, `forget`, `cancel_pairing`, device battery, the BlueZ
  `Agent1` service (`bluez::serve_agent`) and the pure agent state machine
  (`agent.rs`).
- It lacks: joining a hidden network, re-entering the secret of a saved
  profile, NetworkManager's connectivity state, a scan request, the active
  state of a VPN beyond its row.
- The shell (`celestina/src/connectivity/`) runs one lane per service on its
  own thread, validates each `Action` against the last inventory
  (`celestina_shell::connectivity::validate`), and confirms a request by a
  later observation. It calls four commands per service.
- A sheet already holds the keyboard exclusively while it is shown
  (`island/sheets.rs`), and a page's own state lives in the Island
  (`month_offset` in `island/page_sheets.rs`). The polkit card shows how a
  `SecretField` is fed and drawn (`polkit/state.rs`, `polkit/view.rs`).

## Approaches

**How a secret reaches NetworkManager.**

1. *Inline in the activation call* (chosen, the session's call; the author was
   asked and answered only the variant question). The password travels in the
   one `AddAndActivateConnection2` call and NetworkManager stores it system
   wide, as Cuprita does. Covers a new network, a hidden one and a changed
   password. No agent object, no prompt NetworkManager can raise at a time
   the shell does not choose.
2. *A NetworkManager secret agent.* Adds VPNs that ask every time and
   enterprise networks, which the author does not have. It makes the shell
   answer secret requests from any connection at any time, with its own
   storage question. Rejected for now; ADR 0029 names it as the "revisit when".
3. *Keep `nm-applet` as the agent.* Works against the goal.

**Where a request is asked** (the author's choice on the preview): A in the
row, B a step inside the sheet, C a centred card. B was chosen: one pattern
for password, hidden network, pairing code and details, and it stays under
its piece.

**Where the missing NetworkManager calls live.**

1. *In `cuprita-core`* (chosen): one owner for the NetworkManager client, and
   Cuprita gains the same functions. Costs a small unit in Cuprita's plan.
2. *A second client in the shell.* No cross-project unit, but two owners of
   the same recipe, which the root contract forbids.

## Design

### Domain (`celestina-rs/crates/celestina-shell/src/connectivity.rs`)

The action list stays closed and typed, and still has no field for a secret.
New variants:

| Action | Validated against |
|---|---|
| `Join(RowId)` | replaces `JoinSaved`: a saved row, or an open unsaved Wi-Fi row |
| `JoinSecret(RowId)` | a passphrase-class Wi-Fi row, saved or not |
| `JoinHidden` | Wi-Fi enabled |
| `Forget(RowId)` | a saved Wi-Fi or VPN row |
| `SetVpn(RowId, bool)` | a VPN row |
| `SetAirplane(bool)` | always |
| `Scan(Section)` | Wi-Fi enabled, or the adapter powered |
| `Pair(BtAddress)` | a row that is not paired |
| `CancelPair(BtAddress)` | a row that is not paired (the lane ignores a cancel with no pairing running) |
| `ForgetDevice(BtAddress)` | a paired row |

`JoinSecret` and `JoinHidden` carry no secret and no name: they are the
permission to send one. The payload travels beside the checked step (see
"Secret path").

`NetSection` gains `airplane`, `connectivity` (`Full`, `Portal`, `Limited`,
`None`, `Unknown`), `scanning` and `portal_uri`. `BtRow` already has what the sheet shows.
`Failure` gains `WrongSecret`. `Expected` gains `NetForgotten`, `Airplane`,
`BtPaired` and `BtForgotten`. `Editor::Bluetooth` and its row are removed.

Airplane mode is the shell's own state, because NetworkManager has no single
switch: on turns Wi-Fi off and the Bluetooth adapter off and remembers what
each was; off restores them. It is derived as on when both are off and the
shell set it. It is not persisted across a shell restart (the session's call).

### Secret path

- The step's field is a `celestina_ui::SecretField` over a `Secret`, held by
  the Island for the open step only, exactly as the polkit state holds one.
  The view shows the fixed twelve dots.
- On submit the Island moves the `Secret` (it has no `Clone`) into a
  `SecretJoin { row | hidden name, secret }` value with no `Debug` output of
  its content, and sends it on the network lane's queue beside the checked
  step. The Island's field is empty from that moment.
- The lane writes the secret into a `Zeroizing<Vec<u8>>` with the existing
  `Secret::write_line_to`, cuts the newline, borrows it as `&str` for the one
  `connect` call, and drops both. `secret.rs` is not changed.
- `zbus` copies the passphrase into its message buffer. That copy is outside
  the shell's control and ADR 0029 says so.
- Key events carry typed characters as `Option<String>`; the step's keys go
  to `SecretField::handle` first and nowhere else, as in the polkit state.
- No journal line of the connectivity code carries a name, an id or bus text
  (the rule of ADR 0019 that stays).
- A source guard test (`celestina/tests/`) pins: no `Debug`, `Display`,
  `Clone` or `Serialize` on `SecretJoin`, and no `tracing` call in the module
  that holds it.

### `cuprita-core` additions (their own unit)

- `Network::connect_hidden(ssid, password)`: `AddAndActivateConnection2` with
  `802-11-wireless.hidden = true`, the profile volatile until it joins.
- `Network::rejoin(id, password)`: for a saved passphrase profile, delete it
  and join as new, so a changed password needs no agent.
- `NetworkSnapshot.connectivity` from NetworkManager's `Connectivity`
  property, and `NetworkSnapshot.scanning`.
- `Network::scan()`: `RequestScan` on the Wi-Fi device; a refusal for scanning
  too often is not an error.
- The portal's page is opened by the shell with `xdg-open` on
  NetworkManager's check URI, read from `ConnectivityCheckUri`; when it is
  empty the control is not drawn.

### Lanes (`celestina/src/connectivity/`)

- `network.rs` performs the new steps and follows a secret join like any
  Wi-Fi join; a failure whose reason is "no secrets" or "wrong key" on a join
  that carried a secret is `Failure::WrongSecret`.
- `bluetooth.rs` performs `Pair`, `CancelPair`, `ForgetDevice` and discovery.
  `pair` blocks for the whole pairing, so it runs on a thread of its own and
  the lane keeps reading; its result comes back as an observed failure or a
  confirmed `BtPaired`.
- New `pairing.rs`: starts `bluez::serve_agent` on the lane's start, turns
  each `AgentRequest` into a `ConnectivityEvent::Pairing` and sends the
  Island's answer back. One request at a time, as the agent already enforces.
  When registering fails (another agent holds the default) the lane logs the
  kind once and pairing rows say so.
- Discovery and Wi-Fi scanning run only while their sheet is open: the sheet
  sends `Scan` when it opens and the lane stops discovery when it closes or
  after 60 s without a sheet.

### Sheets (`celestina/src/island/pages/`)

Each sheet is a list or one step, as the preview draws them.
[Amendment 1](2026-12-03-celestina-network-bluetooth-amendment-1.md), approved
on 2026-12-03 with version 2 of the preview, replaces the row-click rule
below: a click on a network or device row opens its card and never acts, and
the actions are the card's buttons. Only the general switches (Wi-Fi,
airplane mode, Bluetooth) and the scan control act on one click.

- `network.rs` list: Wi-Fi switch, airplane switch, the portal notice, the
  section "Conectadas", the section "Disponibles" with its scan control, the
  hidden-network row, `Ajustes avanzados…`.
- `bluetooth.rs` list: the switch, "Mis dispositivos", "Cerca". A device
  row, paired or nearby, opens its card (`DeviceDetail`): `Conectar` or
  `Desconectar` and `Olvidar dispositivo` for a paired device, `Emparejar` for
  a nearby one, whose pairing step follows. A nearby row shows no state word.
- New `steps.rs`: the pure step model shared by both sheets (`SheetStep`, not
  the domain's checked `Step`) — `Password`,
  `Hidden`, `NetDetail`, `Confirm`, `Passkey`, `Pin`, `DeviceDetail` — with
  its view (back control in the subtitle, prompt, field or code, the two
  buttons) and its key handling (Enter submits, Escape goes back one level,
  Tab moves between field and buttons).
- A network row has no chevron: the whole row opens its card
  (`NetDetail`), with `Conectar` or `Desconectar` as its primary button and
  `"Olvidar red"` as its secondary one for a saved Wi-Fi profile. A VPN row
  shows its state word instead of a switch and its card switches it. An open
  unsaved row's card warns `"Abierta: lo que envíes se puede leer"`. A click
  on a passphrase row that is not saved opens the password step directly; a
  `WrongSecret` failure reopens it with the reason. Enterprise and WEP rows
  open nothing.
- A pairing request for a device opens that step in the Bluetooth sheet when
  the sheet is open. When it is closed the shell posts one of its own
  notifications; its click opens the sheet on that step (the session's call).
- The network piece shows the `globe` glyph while the connectivity is
  `Portal`, and the new `plane` glyph while airplane mode is on.

### Units and order

| Unit | Delivers | Lands |
|---|---|---|
| `cuprita-core` unit (id to assign) | hidden join, rejoin, connectivity, scan | first |
| `STYLE-ICONS-5` | `plane.svg` in `celestina-style/icons` | before 024, whose list draws it |
| `CEL-I-024` network piece | ADR 0029, domain, lane, secret path, list and step views, fake bus, tests. The sheet shows the new list; rows that need a step are drawn but inert | after the first |
| `CEL-I-025` network assembly | Island step state, keyboard and secret field, portal control, piece glyphs, copy clean-up, VALIDATION rows | in the coordinator's queue |
| `CEL-I-026` Bluetooth piece | domain, lane, agent service, list and step views, fake bus, tests | after 024 (shares `steps.rs`) |
| `CEL-I-027` Bluetooth assembly | Island wiring, the pairing notification, removal of the `Editar…` row and `Editor::Bluetooth`, VALIDATION rows | after 025 |

`CEL-I-024` and `CEL-I-025` take three review rounds (they carry the secret
path); the others two.

### Tests

- Domain: `validate` for every new action, both ways; the pending set for
  each new `Expected`.
- Lanes: against `cuprita-core`'s `FakeNetwork` and `FakeBluetooth` through
  the recording scripts that exist, and against
  `celestina-fake-system`, which grows `AddAndActivateConnection2`, `Delete`,
  `RequestScan`, `Connectivity`, `AgentManager1` and a scripted pairing that
  calls the agent back.
- Secret path: the lane forwards the exact bytes once; a refused step never
  forwards; the source guard above.
- Views: each state of the preview as a view test (texts, what is clickable).
- Nothing in a test or a nest touches the system bus's real NetworkManager or
  BlueZ: nests run with `--own-bus`.

### Left to the author's live check

Joining with a real password, a wrong password, forgetting, a real portal,
pairing a phone and a keyboard, battery readings. They become `VAL-CEL-I-025`
and `VAL-CEL-I-027` rows.

## Left to the builder

- The exact names of the new copy strings.
- Whether `steps.rs` is one file or one per sheet once written.
- How the 60 s discovery limit is clocked inside the lane.
