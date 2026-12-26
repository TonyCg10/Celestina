# ADR 0029: A connectivity secret travels beside the checked action

- **Date:** 2026-12-01
- **Status:** proposed
- **Supersedes:** [ADR 0019](0019-connectivity-secrets-never-pass-through-the-shell.md).
  Its journal rule stays and is restated in decision 6.
- **Amends:** [ADR 0018](0018-connectivity-reads-state-and-offers-a-closed-action-list.md):
  the closed action list of its second Decision bullet and the list of
  actions with no variant in its third.
- **Amended by:** [ADR 0033](0033-networkmanager-secrets-are-asked-by-the-shells-agent.md):
  decisions 1 and 8 and the first Alternative, while the shell's secret agent
  is registered.
- **Number:** written by the unit `CEL-I-024`; provisional until landing. If
  another unit lands a number first, the landing renumbers this file and its
  index row.

## Context

The author keeps `nm-applet` and `blueman` hidden in the tray because the
shell's network and Bluetooth sheets only list and toggle. On 2026-11-30 the
author asked for both sheets to do the whole job, so that both programs can be
removed. ADR 0018 named that request as its "Revisit when" (airplane mode,
VPN, pairing), and so did ADR 0019 (passwords entered in the shell).

The [design](../../../docs/superpowers/specs/2026-12-01-celestina-network-bluetooth-design.md)
weighs three ways for a Wi-Fi password to reach NetworkManager. The author
chose where the shell asks (a step inside the sheet) on the preview; the
session that wrote the design chose the way the secret travels, and this
record states that choice for the author to accept or refuse.

The status stays `proposed` until the author sets it: this directory's
convention names no case where a session accepts a record, and the session
that wrote it did not ask the author to accept it.

Four units deliver the decision. `CEL-I-024` (the network piece) writes this
record and builds the domain, the network lane and the secret path. `CEL-I-025`
wires the Island: the step, its keyboard and its secret field. `CEL-I-026` and
`CEL-I-027` build and wire Bluetooth, the pairing agent included. Until each
lands, its part of this record is a ruling and the shell does not yet do it.

## Decision

1. **Inline, with no agent.** A Wi-Fi password travels in the one
   `AddAndActivateConnection2` call that joins the network, through
   `cuprita-core`. The shell registers no NetworkManager secret agent.
   NetworkManager stores the secret itself.
2. **The action list grows and stays closed.**
   `celestina_shell::connectivity::Action` gains the variants below, and
   `Join` replaces `JoinSaved`. The shell checks each against the last
   confirmed inventory before any call, as ADR 0018 rules.

   | Action | Validated against |
   |---|---|
   | `Join(RowId)` | a saved row, or an open unsaved Wi-Fi row |
   | `JoinSecret(RowId)` | a passphrase-class Wi-Fi row, saved or not |
   | `JoinHidden` | Wi-Fi enabled |
   | `Forget(RowId)` | a saved Wi-Fi or VPN row |
   | `SetVpn(RowId, bool)` | a VPN row |
   | `SetAirplane(bool)` | always |
   | `Scan(Section)` | Wi-Fi enabled, or the adapter powered |
   | `Pair(BtAddress)` | a row that is not paired |
   | `CancelPair(BtAddress)` | a row that is not paired; a cancel with no pairing running does nothing |
   | `ForgetDevice(BtAddress)` | a paired row |

   Creating or editing a profile, exporting one, trusting or blocking a
   device and holding a power profile still have no variant.
3. **No action carries a secret.** `JoinSecret` and `JoinHidden` hold no
   password and no network name: they are the permission to send one. The
   payload is a `SecretJoin` value (the row or the hidden network's name, and
   the secret). It travels on the network lane's queue beside the checked
   step. A refused step forwards nothing.
4. **The secret's path.**
   - The Island holds a `celestina_ui::Secret` under a `SecretField` for as
     long as the password step is open, as the polkit card does. The view
     draws twelve fixed dots. The step's keys go to the field and nowhere
     else.
   - On submit the Island moves the `Secret` into the `SecretJoin`. `Secret`
     has no `Clone`, so the Island's field is empty from that moment. Leaving
     the step or closing the sheet clears it.
   - The lane writes the secret into a `Zeroizing<Vec<u8>>` with the existing
     `Secret::write_line_to`, cuts the newline, lends the bytes as `&str` for
     the one client call and drops both.
   - `celestina/crates/celestina-ui/src/secret.rs` does not change. A unit
     that finds it must change stops and tells the author.
5. **A guard pins the type.** `SecretJoin` has no `Debug`, `Display`, `Clone`
   or `Serialize`, and its module makes no `tracing` call. A source guard test
   under `celestina/tests/` reads the module and fails on any of them.
6. **The journal rule of ADR 0019 stays.** A journal line of the connectivity
   code carries fixed tokens only: an error kind, a step kind, a refusal key,
   a typed failure or a typed request error. It carries no network or device
   name, no row id, no address and no text the bus or a daemon returned. The
   two exceptions ADR 0019 lists (a worker thread's spawn error, the editor's
   start error) stay. The shell reads no connection settings.
7. **A password appears in one place.** It is in no log line, `Debug` output,
   process argument, environment variable or file the shell writes, and in no
   D-Bus message other than the one NetworkManager needs.
8. **A changed password.** A saved passphrase network whose password no longer
   works fails as `WrongSecret` and the row offers the password step again.
   The shell then joins with the new password as a new profile, and the old
   saved profile is removed only once that join works and the new profile is
   saved (`rejoin` in `cuprita-core`). A join that fails leaves the old
   profile as it was.
9. **Airplane mode is the shell's own state.** NetworkManager has no single
   switch.
   - Turning it on reads the Wi-Fi switch afresh, remembers it and turns
     Wi-Fi off. The mode is on only while the shell turned Wi-Fi off and
     Wi-Fi is still off.
   - Bluetooth follows the mode, not the request. Once the mode is on, the
     adapter is read afresh and, if it is on, turned off and remembered. A
     request whose Wi-Fi half fails, is denied or times out never touches
     the adapter.
   - Turning the mode off puts Wi-Fi back as it was, and turns on again an
     adapter the mode turned off, if it is still off.
   - A radio somebody turns on while the mode is on is theirs. Wi-Fi turned
     on ends the mode, and nothing is remembered of either radio. An adapter
     turned on is no longer remembered, and the sheets show the mode as off
     while it is on. Asking for the mode again then turns that adapter off
     again and remembers it.
   - The adapter's half and the person's own requests are served in the
     order they arrive. An adapter turned on in the instant between the mode
     taking hold and its half arriving is turned off by that half; turned on
     after it, the adapter stays on.
   - The shell does not persist the mode. After a shell restart it reads as
     off, whatever the radios are, and turning it off changes nothing.
10. **Bluetooth pairing goes through BlueZ's `Agent1`, served by the shell.**
    The shell registers as BlueZ's default agent and answers a pairing in a
    step of the Bluetooth sheet: confirm a passkey, show one to type, or take
    a PIN. The agent serves one request at a time. If another agent holds the
    default, pairing rows say so and the rest of the sheet works.
11. **Tests stay off the real services.** No test and no nested session
    changes the author's NetworkManager or BlueZ. Writes go to
    `cuprita-core`'s fakes and to `celestina-fake-system`.

## Alternatives

- **A NetworkManager secret agent in the shell.** It would add VPNs that ask
  for a password on every start and enterprise networks. The author has
  neither. An agent must answer a secret request from any connection at any
  time, including times the shell did not choose, and it raises the question
  of where the shell stores what it is asked for. Rejected for now.
- **Keep `nm-applet` as the agent.** The author asked to remove it.
- **A second NetworkManager client in the shell** for the calls
  `cuprita-core` lacks (hidden join, rejoin, connectivity, scan). The root
  contract forbids two owners of one recipe. The calls go into `cuprita-core`
  in a unit of Cuprita's plan, and Cuprita gains them too.

## Consequences

- A password now passes through the shell's process. ADR 0019 kept it out.
  The shell holds it from the first key to the end of the one client call.
- `zbus` copies the passphrase into its message buffer to send it. That copy
  is outside the shell's control: the shell cannot zero it or bound its life.
- NetworkManager stores the secret system-wide, as it does for a profile made
  by Cuprita. The shell offers no per-user storage.
- Entering a changed password that works replaces the saved profile with a
  new one. Settings the author had edited on the old profile (a static
  address, DNS, a MAC setting) are lost with it.
- Enterprise (802.1X) and WEP networks stay shown and not clickable. Creating
  or editing a VPN, and a VPN that asks for a password on every start, stay
  outside the shell. `nm-connection-editor` stays reachable from the network
  sheet for them.
- The guard test reads source text. It catches a derive or a `tracing` call
  in the module; it does not catch code elsewhere that takes the borrowed
  `&str` and copies it. Review of the lane covers that.
- The shell becomes BlueZ's pairing agent. With `blueman` still running, one
  of the two fails to register as the default.
- A real password, a wrong one, forgetting, a real portal and pairing real
  devices are left to the author's live rows (`VAL-CEL-I-025`,
  `VAL-CEL-I-027`).

## Revisit when

- The author needs a VPN that asks for its password on every start, or an
  enterprise network. Both need a NetworkManager secret agent, which is a new
  decision with its own storage design.
- A password is found in a log line, a `Debug` output, an argument, an
  environment variable or a file.
- `zbus` or `cuprita-core` gains a way to send a secret without an unzeroed
  copy.
- Deleting and re-adding a profile on a changed password loses settings the
  author needs.

## Amendment (2026-12-03): where a pairing question shows (CEL-I-027)

The shell has no notification of its own that carries an action, so a pairing
question from BlueZ cannot wait in one for a click. An incoming question opens
the Bluetooth page by itself, on the Island the keyboard or the focused output
would reach, or on the one that already shows the page. When the page cannot
be shown, the question is cancelled and the device sees the pairing refused.
That happens when polkit holds the keyboard, when another sheet is open, or
when the device is not in the list.

This changes decision 10. The shell's agent registers as BlueZ's default at
start. If `blueman` is running, the shell takes that role from it, and the
Consequences line about one of the two failing to register no longer holds.
Pairing rows still say so when the registration fails.
