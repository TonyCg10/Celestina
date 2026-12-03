# Amendment 1 to the network and Bluetooth design and plan: a row click opens its card

- **Date:** 2026-12-03, approved by the author the same day (`Aprobado`).
- **Preview:** <https://claude.ai/artifact/1oJ6pMZmT7WV5ZiG3vNdHv>, version 2 (`v2: clic abre la tarjeta`), private; its source is outside the repository at `previews/2026-11-30-red-bluetooth/template.html` beside the checkout (version 1 kept as `template-v1.html`).
- **Amends:** [the design](2026-12-01-celestina-network-bluetooth-design.md) ("Sheets") and [its plan](../plans/2026-12-01-celestina-network-bluetooth-plan.md) (Tasks 5.1, 6.3, unit 7). The unit that implements each part updates those documents in its own branch.

## Why

The author, 2026-12-02: a click on a network or a device must not run its action (connect, disconnect); it must open its card, because a stray click can cut a connection by mistake.

## What was true on `main` (`0f7c15c1`)

- `celestina/src/island/pages/network.rs` `request()` makes a row click join, leave or switch a VPN. Only the chevron (`more_key`) opens `SheetStep::NetDetail`.
- `steps.rs` `DetailParts` offers only Leave and Forget; the detail has no Connect.
- `steps::opens` sends an unsaved passphrase row to `SheetStep::Password`.
- Nothing of the steps is live until `CEL-I-025`.

## The rule

1. A click or Enter on any network row or device row opens its card. It never sends a connectivity action.
2. Exception: an unsaved passphrase Wi-Fi row opens `SheetStep::Password` directly (that step is its card; nothing happens without typing and Enter). The hidden-network row opens `SheetStep::Hidden`, as now.
3. Only the general switches act on one click: Wi-Fi, airplane mode, Bluetooth power. The scan control stays a one-click control (it changes no connection).
4. The chevron goes: the whole row is the control. `more_key` and `Trailing::TextMore` are removed if nothing else uses them.
5. A VPN row loses its switch; its trailing is the state word (`Conectada` / `Desconectada`) and it opens its card.

## Cards and their buttons

Primary button is the filled accent button on the right; secondary is the danger text button on the left (as the preview draws them). Enter on a card presses the primary button; Escape goes back.

| Row | Card shows | Primary | Secondary |
|---|---|---|---|
| Wi-Fi connected | state, security, signal, address | `Desconectar` → `Leave` | `Olvidar red` → `Forget` |
| Wi-Fi saved, not connected | state, security, signal | `Conectar` → `Join` (a `WrongSecret` reopens the password step) | `Olvidar red` |
| Wi-Fi open, unsaved | state, security with the warning `"Abierta: lo que envíes se puede leer"`, signal | `Conectar` → `Join` | — |
| Wired | state, address | `Desconectar` / `Conectar` | — |
| VPN | state, type | `Conectar` / `Desconectar` → `SetVpn` | `Olvidar` → `Forget` only if the domain allows it today |
| Device connected | state, battery, type | `Desconectar` → `DisconnectDevice` | `"Olvidar dispositivo"` → `ForgetDevice` |
| Device paired, not connected | state, battery if any, type | `Conectar` → `ConnectDevice` | `"Olvidar dispositivo"` |
| Device nearby, unpaired | `"Cerca, sin emparejar"`, type | `Emparejar` → `Pair`, then the agent's step | — |

Enterprise and WEP rows keep no action and the `En ajustes avanzados` word; their click does nothing (no card) unless the builder finds a card with only facts reads better — the builder's call, said in the evidence.

## Code consequences

- `SheetStep::NetDetail` covers every network row; `DetailParts` gains `join: bool` and, for VPNs, `vpn: Option<bool>`; `StepAsk` gains `Join(RowId)`, `SetVpn(RowId, bool)`, `Connect(BtAddress)`, `Pair(BtAddress)`.
- `net_line` / the Bluetooth line keep `action: None` for rows; `steps::opens` answers the card for `row_key`.
- The page's `action_for` no longer returns row actions; tests that pin a row click to `Join`/`Leave`/`ConnectDevice` are rewritten to pin the card it opens and the action its primary button asks.
- Before `CEL-I-025` lands, rows are inert on `main` once this change lands (no steps are live yet). `CEL-I-025` therefore carries the network half of this amendment together with the Island wiring, so `main` never has rows that do nothing.
- Copy additions: `NET_DISCONNECTED_VPN` (`Desconectada`), `STEP_CONNECT` (`Conectar`), `STEP_PAIR` (`Emparejar`), `STEP_FORGET_DEVICE` (`"Olvidar dispositivo"`), `STEP_OPEN_WARNING` (`"Abierta: lo que envíes se puede leer"`), `BT_NEARBY_STATE` (`"Cerca, sin emparejar"`); names are the builder's call.

## Where it lands

- Network half: in `CEL-I-025`.
- Bluetooth half: built this way from the start in `CEL-I-026` (cards and views) and `CEL-I-027` (wiring).
