# Evidence: the network assembly (CEL-I-025)

- **Date:** 2026-12-03
- **Scope:** `CEL-I-025`: the Island's step state (`celestina/src/island/step_state.rs`), the
  keys and clicks of the network steps (Task 5 of
  [the plan](../../../docs/superpowers/plans/2026-12-01-celestina-network-bluetooth-plan.md)),
  the cards of [amendment 1](../../../docs/superpowers/specs/2026-12-03-celestina-network-bluetooth-amendment-1.md)
  (a row click opens its card; actions are card buttons), the secret join, the portal control,
  the scan on opening, the network piece's `plane` and `globe` glyphs, copy that named
  `nm-applet`, and the row `VAL-CEL-I-025`. It does not edit `celestina-ui`'s `secret.rs`,
  `connectivity/` or `docs/superpowers/`.
- **Environment:** worktree `celestina-CEL-I-025` over `origin/main` `5b1d5fb0` (after `CEL-I-026`); pinned toolchain
- **Artifact:** not applicable in the session (the landing builds, verifies and runs the smoke)
- **Preview:** variant B of the network and Bluetooth preview, version 2 ("clic abre la
  tarjeta"), approved by the author on 2026-12-01 and its amendment on 2026-12-03
  (<https://claude.ai/artifact/1oJ6pMZmT7WV5ZiG3vNdHv>; private).

## Procedure

From `celestina/`:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test -p celestina --locked --lib island
cargo test -p celestina --locked --lib connectivity
cargo test -p celestina --locked --lib sheet::
cargo test -p celestina --locked --lib pieces
cargo test -p celestina --locked
cargo test -p celestina --locked --lib app::tests
cargo test -p celestina --locked --test connectivity_secret_guard
```

From the root: `bash scripts/check-architecture-contract.sh`,
`bash scripts/check-documentation-contract.sh`, `python3 scripts/check-language-contract.py`.

## Result

- **Exit:** every command exits 0. Tests passed, 0 failed: island 827, connectivity 165,
  sheet 180, pieces 145, the app 35, the secret guard 9; the whole package 3450.
- **Observed:**
  - A click or Enter on a network row sends nothing: it opens the password step (an unsaved
    passphrase network, or a saved one whose password failed) or the row's card. The card's
    buttons send `Leave`, `Join`, `Forget` or `SetVpn`, each only when the domain accepts it.
    An unsaved enterprise, WEP or wired row has no button and opens nothing; so does a row
    whose request is pending, and an open step of such a row sends nothing.
  - While a step is open every key goes to it first. Typed text reaches the secret field and
    nothing else; Escape goes back one level, then closes the sheet; Tab walks the parts the
    step draws; Enter in a field presses the primary button.
  - Submit moves the `Secret` out once into the join and leaves an empty field; the action
    prints as `SecretJoin(..)` and `IslandAction` is not `Clone`. Back, Escape, a card
    button, the sheet closing or replaced, the page switched, the keyboard lost and a row that
    vanished all wipe the secret and the typed name.
  - A refused password on the row just joined reopens its step with the reason.
  - The portal control asks the app, which opens the URI its own state holds with
    `xdg-open` through the launcher; nothing in the journal names the URI.
  - Opening the Network page asks for one scan when Wi-Fi is on.
  - The network piece shows `plane` in airplane mode and `globe` behind a portal.
- **Review:** 2 rounds (Opus, with `code-review`; implementers Sonnet and Fable): round 1
  found 1 defect (a pending row reopened its card or step with live buttons) and 7 smaller
  findings, of which 3 were fixed (the redraw after the opening's scan, the missing-secret
  copy, input-method text and paste in the name field); round 2 found 2 comment fixes, done
  by the session. Deferred findings are under Follow-up. `/simplify` by the session: the step's subtitle reuses the
  subtitle row.

## Limits

- No nest, no smoke and no run of the shell in the session: nothing was seen on a screen.
  Focus rings, the subtitle with its back control and the cards were checked by structure,
  keys and roles only.
- No real NetworkManager. The author's row `VAL-CEL-I-025` covers a real password, a wrong
  one, a hidden network, forgetting, a VPN, a portal and airplane mode.
- `App::open_portal` and `App::secret_join_request` have no test: `App` has no seam for
  them. Their parts (`portal_page`, `forward_secret`) are tested.
- Differences from the preview: the Island's own page (not a sheet) shows the back control
  before its title, which the preview does not draw; the danger button has no hover tint;
  the open-network warning shows on a connected open network too.
- Rows keep an action only so they stay focusable; the Island reads `steps::opens` before
  any row action and the page never returns it.

## Follow-up

- A row that leaves a scan result for an instant closes its open step and loses what was
  typed (the plan's review focus 3 wants the step to go back when its row vanishes).
- The card's state word reads `Conectada` behind a portal, where the list says
  `Sin internet`, and does not show a pending request.
- A held Backspace in the secret field removes one character: repeats are dropped, as the
  polkit card drops them.
- Escape with a step open and a sheet queued both leaves the step and drops the queue.
- A VPN that lacks its secrets says `Faltan las credenciales` and its card offers only a
  retry: VPNs that ask for a secret are a non-goal.

- The Bluetooth assembly (`CEL-I-027`) adds its steps to `StepState`: `step_activate` opens
  steps only on the Network page, `run_ask` answers nothing for the device asks, `field_kind`
  knows no PIN and `step_back` focuses only network rows.

## Landing

- **Base revision:** `5b1d5fb027b0364f7119a3d84a6f31d75aa3792e`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:6cf8311f4634e8482a86cc88541b48896d2e674c24e6a62bc551579445172538, verification_fingerprint sha256:f3ea6ce319e745220a44ac5ffd0e244f42d719dcf291723f0a38f1b0fd6e45bf
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
