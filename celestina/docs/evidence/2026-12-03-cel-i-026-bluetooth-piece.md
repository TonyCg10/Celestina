# Evidence: the Bluetooth piece (CEL-I-026)

- **Date:** 2026-12-03
- **Scope:** `CEL-I-026`, an ordinary unit (+4123/-250 outside documents; no
  sensitive path): the Bluetooth lane (pairing, forgetting, cancelling, a
  limited search), the new pairing agent `celestina/src/connectivity/pairing.rs`,
  the connectivity events and handle in `connectivity/mod.rs`, the state in
  `connectivity/state.rs`, the fake bus, the Bluetooth page, its cards and its
  pairing steps in `celestina/src/island/pages/`, and additions to
  `celestina/src/copy.rs`. It does not edit `app.rs`, `command.rs`,
  `pieces/mod.rs`, `celestina-rs/` or `celestina-ui`'s `secret.rs`.
- **Environment:** worktree `celestina-CEL-I-026` over `origin/main` `f7b1c7c9`;
  pinned toolchains
- **Artifact:** not applicable in the session (the landing builds, verifies and runs the smoke)
- **Preview:** version 2 of the network and Bluetooth preview
  (<https://claude.ai/artifact/1oJ6pMZmT7WV5ZiG3vNdHv>; private): variant B chosen
  by the author on 2026-12-01, amendment 1 (a row click opens its card)
  approved on 2026-12-03;
  [design](../../../docs/superpowers/specs/2026-12-01-celestina-network-bluetooth-design.md)

## Procedure

From `celestina/`:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test -p celestina --locked connectivity
cargo test -p celestina --locked island
cargo test -p celestina --locked --test connectivity_bus
cargo test -p celestina --locked --test connectivity_secret_guard
cargo test -p celestina-fake-system --locked
```

From the root:

```sh
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
```

## Result

- **Exit:** every command exits 0. Tests passed, 0 failed: connectivity 165,
  island 790, the bus tests 14, the secret guard 7, the fake bus 8.
- **Observed:**
  - `Pair` runs on a thread of its own over a client of its own; the lane
    keeps reading while it blocks, the row stays pending past the usual window
    while the thread works, a failure fails the row by kind and a success is
    confirmed by the next read. Stopping the handle does not wait for it.
  - `ForgetDevice` confirms when the row is gone; `CancelPair` reaches the
    canceller only for the device being paired; a search stops after 60 s
    (clock injected), and a second `Scan` arms the limit again.
  - The pairing agent turns BlueZ's requests into `PairingAsk` steps for a
    listed device, publishes `Withdrawn` for a request BlueZ withdrew while it
    was shown, answers `Cancelled` for a device no row names, and drops an
    answer for another device than the one that waits. A starter that fails
    publishes `PairingUnavailable` once and the lanes keep working. Through
    the real `BluezBluetooth` and `serve_agent` on the fake bus, a pairing asks
    for its passkey and completes on `Yes`.
  - The running shell does not start the agent: `ConnectivityHandle::start_pairing`
    exists for `CEL-I-027` to call from `app.rs`, because registering takes
    BlueZ's default agent from the author's running blueman.
  - The Bluetooth page draws the preview's list: the switch, "Mis
    dispositivos" with battery on any paired row that reports one, "Cerca"
    with no state word and the searching text, a pairing failure under its
    row, a note when pairing is unavailable. Following amendment 1, no device
    row asks for an action; each opens its card (`DeviceDetail`), whose
    buttons (`Conectar`/`Desconectar`, `Olvidar dispositivo`, `Emparejar`)
    exist only when the domain accepts their action. The three pairing steps
    draw the code as two groups of three digits. One view test per state of
    the preview's Bluetooth half.
- **Review:** 2 rounds (Opus, with `code-review`; implementers Fable and
  Sonnet). Round 1 found 2 defects (an answer not bound to its device;
  pairing unavailability never drawn) and 1 smaller one (the PIN rule), fixed;
  round 2 found none. Three deferred, under Follow-up. `/simplify` by the
  session: the section label builder moved to `rows.rs`.

## Limits

- No nest, no smoke and no run of the shell in the session: nothing was seen on
  a screen. Views were checked by structure, texts, keys and roles.
- No real BlueZ: the lane ran against `cuprita-core`'s fake and the fake bus.
  blueman was not touched. Pairing a phone and a keyboard, battery and a pairing
  started from the device are the author's row `VAL-CEL-I-027`, written by
  `CEL-I-027`.
- Cards and pairing steps are drawn by tests only: no step is live until
  `CEL-I-027`. Device rows open nothing on screen meanwhile; the `Editar…`
  row (blueman-manager) stays until `CEL-I-027` removes it.

## Deviations from the preview and the plan

- `Editar…` stays (Task 6.3 said none): it is the way to pair until the cards are wired.
- No spinner beside the searching text; the code has no letter spacing.
- The note `"No se puede emparejar desde aquí"` under "Cerca" is not in the preview;
  the design asks that pairing rows say so when the agent cannot register.
- `Cancelar` on the passkey and PIN steps asks to go back; `CEL-I-027` answers
  `Cancel` when a pairing step is left.
- The card's kind line is left out for a device of unknown kind; every input device
  reads as a mouse (the lane cannot tell a keyboard).

## Follow-up

- `cuprita-core`'s `AgentRequest` names the device by its BlueZ alias, so the agent
  resolves the alias against the listed rows; a Cuprita unit that adds the address
  removes that guess.
- A cancelled pairing shows a failure note under its row (`CEL-I-027`).
- Discovery stops after 60 s, not when the sheet closes (`CEL-I-027`).
- A withdrawn request followed by a new one from the same device could take a stale
  answer; binding the answer to the passkey or a request id closes it.
- `cuprita-core`'s `pair` and `AgentHandle::drop` print the device path and bus
  errors to stderr.

## Landing

- **Base revision:** `dc0719d138b3f29672aa7ca0c4f8279e53ee7df4`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:9a2ce38f4f7b463f8c9cbb086fe7206acfd92f4e58790dd4ce95fdedb855237c, verification_fingerprint sha256:4ad473eace0cf24031e841f60cce97bfcc0940dd34aa2dcde4e2ee88980f734e
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
