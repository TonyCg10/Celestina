# Evidence: the network piece (CEL-I-024)

- **Date:** 2026-12-01
- **Scope:** `CEL-I-024`: ADR 0029 (0019 superseded, 0018 amended); the connectivity
  domain of `celestina-shell`; the network lane, the secret join and airplane mode in
  `celestina/src/connectivity/`; the fake bus; the network page, its rows and the step
  model in `celestina/src/island/pages/`; additions to `celestina/src/copy.rs`. It does not
  edit `app.rs`, `command.rs`, `pieces/mod.rs` or `celestina-ui`'s `secret.rs`.
- **Environment:** worktree `celestina-CEL-I-024`, stacked on `CUP-NM-SHELL` and
  `CEL-TRACKS-DOCS-24`, over `origin/main` `6d5a7ee3`; pinned toolchains
- **Artifact:** not applicable in the session (the landing builds, verifies and runs the smoke)
- **Preview:** variant B of the network and Bluetooth preview, chosen by the author on
  2026-12-01 (<https://claude.ai/artifact/1oJ6pMZmT7WV5ZiG3vNdHv>; private);
  [design](../../../docs/superpowers/specs/2026-12-01-celestina-network-bluetooth-design.md)

## Procedure

From `celestina/`:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test -p celestina --locked connectivity
cargo test -p celestina --locked island
cargo test -p celestina --locked --test connectivity_secret_guard
cargo test -p celestina --locked --test connectivity_bus
cargo test -p celestina-fake-system --locked
```

From `celestina-rs/`: `cargo fmt --all -- --check`,
`cargo clippy -p celestina-shell --all-targets --locked -- -D warnings`,
`cargo test -p celestina-shell --locked connectivity`. From the root:

```sh
bash scripts/check-architecture-contract.sh
bash scripts/check-documentation-contract.sh
python3 scripts/check-language-contract.py
```

## Result

- **Exit:** every command exits 0. Tests passed, 0 failed: connectivity 129, island 768,
  the secret guard 7, the bus tests 13, the fake bus 5, the domain 52.
- **Observed:**
  - The action list gains the ten variants of ADR 0029; none carries a secret or a name.
    `validate` is tested both ways for each.
  - A `SecretJoin` travels on the network lane's queue beside its checked step. Its types
    derive nothing: compile-time assertions refuse `Debug`, `Display`, `Clone` and
    `PartialEq` on them, and the guard test reads the module's source and fails on a
    derive, a formatting or printing macro, an owned copy or a `tracing` call. A refused step never
    reaches the client (tested with the recording fake).
  - Through the real `NmNetwork` on the fake bus, a secret join records
    `nm:AddAndActivate(hidden=false,secret=yes)` once and deletes the replaced profile
    after the join works; a hidden one records `hidden=true,secret=yes`; no recorded line
    holds the passphrase or the hidden name.
  - A row whose last join failed for its secret resolves `WrongSecret`, with a secret sent
    or with the saved one; so does a passphrase the client refuses for its length.
  - Airplane mode: the network lane remembers the Wi-Fi switch from a fresh read and turns
    it off; the adapter follows only once the mode took hold, through a relay on the
    Bluetooth lane's queue, which remembers and restores it. Tested sequences: both radios
    on and back, a denied Wi-Fi half (the adapter is not touched), no network service, a
    radio turned on by hand during the mode, the mode asked again, an adapter already off.
  - A hidden network's name is kept byte for byte, or refused when it holds a control,
    bidirectional or invisible character.
  - The network page draws the preview's list (Wi-Fi and airplane switches, portal notice,
    two sections, scan control, hidden row, advanced row) and three steps, one view test
    per network state of the preview. Nodes that open a step are drawn and ask nothing:
    the Island holds no step until `CEL-I-025`.
- **Review:** 3 rounds (Opus, with `code-review`): round 1 found 4 defects and 5 smaller
  findings, fixed; round 2 found 1 defect and 4 smaller ones in the airplane redesign,
  fixed; round 3 found none. Deferred findings are under Follow-up. `/simplify` by the
  session over the lane, the secret module, the steps and the page: one mapping added.

## Limits

- No nest, no smoke and no run of the shell in the session: nothing was seen on a screen.
  The views were checked by structure, texts, keys and roles.
- No real NetworkManager: the lane ran against `cuprita-core`'s fake and the fake bus.
  A real password, a wrong one, a hidden network, forgetting, a portal and airplane mode
  are the author's row `VAL-CEL-I-025`, written by `CEL-I-025`.
- Differences from the preview: VPN and wired rows stay listed while Wi-Fi is off or
  airplane mode is on; the empty-state lines are left aligned; section labels have no
  letter spacing; the scan in progress is a word with no spinner; the portal notice is
  taller than the preview's 36 px; the forget button is a filled control with danger ink.
- Until `CEL-I-025` lands: a passphrase network that is not saved, a saved one whose
  secret failed, the hidden row, a row's chevron and the portal's button do nothing; a
  hidden join has no row to report its outcome on.
- `zbus` copies the passphrase into its message buffer, outside the shell's control
  (ADR 0029). A secret join queued behind a lane that waits on a client call stays in the
  queue until that call ends.
- Copy that names `nm-applet` or `blueman` is not removed: `CEL-I-025` does it.

## Follow-up

- The Bluetooth lane accepts `Pair`, `CancelPair`, `ForgetDevice` and `Scan` and performs
  none until `CEL-I-026`; its journal line calls them steps of another lane.
- `state.rs` repeats the domain's rule from an action to what it expects.
- An empty secret typed for an open hidden network must become no secret before the join
  is built (`CEL-I-025`).
- The airplane switch can read off for a few milliseconds between the mode's confirmation
  and the adapter's pending power-off; a half of the mode sent to a Bluetooth lane with no
  state yet shows as a refused power-off on the adapter's row.
- A power-on of the adapter asked in the instant before the mode's half arrives is undone
  by it: the queue's order is the only order the lane has (ADR 0029, decision 9).
- The older test `failed_retries_start_no_watcher_and_a_lane_keeps_one_for_life` failed
  once for the reviewer under load and passed 10 of 10 alone: `read()` publishes before
  the watcher starts.

- The password step could refuse a passphrase shorter than 8 bytes before sending
  (`CEL-I-025`).
- The 10 s scan word can stay after the window when no signal arrives; the lane could
  schedule a read at its end.
- Bluetooth discovery: the design stops it when the sheet closes, the plan builds only
  the 60 s limit (`CEL-I-026`, `CEL-I-027`).

## Landing

- **Base revision:** `e8d1176a3be045c7749ae24d7f53fc84fe036cb0`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:e579b677fca3b3407092681c180d5fce7e471167e3ec764eba85a23976933b8d, verification_fingerprint sha256:6c6345b5a8a3838f9abb285c587d4ed83aa70abad34da82f4dd58945472ac195; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:5e271bc73e0451036db5c1901f8c6700778ec0365ab52b02213b40c4d405fdc0, verification_fingerprint sha256:bdf1f01d055fc0616141444c2e06baaf7d79efae197885f3f16168729c9be91b
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
