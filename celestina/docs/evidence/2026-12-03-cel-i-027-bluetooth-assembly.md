# Evidence: the Bluetooth assembly (CEL-I-027)

- **Date:** 2026-12-03
- **Scope:** `CEL-I-027`: the Bluetooth steps in the Island's step state
  (`celestina/src/island/step_state.rs`, `page_sheets.rs`), the routing of pairing questions and
  answers in `app.rs`, the pairing agent started in `main.rs`, the scan when the Bluetooth page
  opens, the cancel mark that hides a failure the person asked for, the removal of
  `Editor::Bluetooth`, the `Editar…` row and the blueman editor, the amendment of
  [ADR 0029](../decisions/0029-connectivity-secrets-travel-beside-the-action.md) and the row
  `VAL-CEL-I-027`. It does not edit `celestina-ui`'s `secret.rs`.
- **Environment:** worktree `celestina-CEL-I-027` over `origin/main` `ece31734`; pinned toolchains
- **Artifact:** not applicable in the session (the landing builds, verifies and runs the smoke)
- **Preview:** variant B of the network and Bluetooth preview, version 2, approved by the author
  on 2026-12-01, and
  [amendment 1](../../../docs/superpowers/specs/2026-12-03-celestina-network-bluetooth-amendment-1.md),
  approved on 2026-12-03 (<https://claude.ai/artifact/1oJ6pMZmT7WV5ZiG3vNdHv>; private);
  [plan](../../../docs/superpowers/plans/2026-12-01-celestina-network-bluetooth-plan.md), unit 7

## Procedure

From `celestina/`:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test -p celestina --locked
cargo test -p celestina --locked --lib island
cargo test -p celestina --locked --lib connectivity
cargo test -p celestina --locked --lib app::tests
```

From `celestina-rs/`: `cargo fmt --all -- --check`,
`cargo clippy -p celestina-shell --all-targets --locked -- -D warnings`,
`cargo test -p celestina-shell --locked connectivity`. From the root:
`bash scripts/check-architecture-contract.sh`, `bash scripts/check-documentation-contract.sh`,
`python3 scripts/check-language-contract.py`.

## Result

- **Exit:** every command exits 0. Tests passed, 0 failed: the whole package 3478, of which
  island 851, connectivity 167 and the app 37; the domain 52. One run of the whole package
  out of three failed the older `failed_retries_start_no_watcher_and_a_lane_keeps_one_for_life`
  under load (named in `CEL-I-024`'s follow-up); it passed alone and in the other runs.
- **Observed:**
  - A click or Enter on a device row opens its card and sends nothing. The card's buttons send
    `ConnectDevice`, `DisconnectDevice`, `Pair` or `ForgetDevice`, each only when the domain
    accepts it.
  - The shell has no notification of its own with an action (checked with
    `rg "fn .*notify" celestina/src/notifications celestina/src/app.rs`: none), so the plan's
    fallback is built. A pairing question goes to the Island that shows the Bluetooth page, else
    to the one the keyboard or the focused output would reach, which opens the Bluetooth page
    by itself on the question's step. A question that cannot be shown (a polkit prompt holds the
    keyboard, another sheet is open, the device is not listed) is cancelled at once.
  - Yes, No and a PIN that `pin_is_sound` accepts answer the agent through
    `ConnectivityHandle::answer_pairing`. A withdrawn question closes its step with no answer.
  - Leaving an unanswered pairing step by any path (Back, Escape, its cancel button, the sheet
    closed, the page switched, the keyboard lost) cancels it once: `Cancel` for a confirm or PIN
    question, `CancelPair` for a passkey typed on the device. A question of another device
    cancels the open one first; a new question of the same device replaces it.
  - A failure the person caused by cancelling shows no note under its row; any other failure
    still does.
  - Opening the Bluetooth page asks for one scan when the adapter is powered.
  - `main.rs` starts the pairing agent once, beside the connectivity workers; tests never start
    one.
  - The `Editar…` row, `Editor::Bluetooth`, the blueman editor and four strings are gone; the
    last refusal that named blueman now points at the device's card.
- **Review:** 2 rounds (Opus, with `code-review`; implementer Sonnet). Round 1 found 7 defects
  (a question that ended cancelled still changed the screen or took over another page's step;
  a question could arrive before its device was listed; a passkey step of a device listed as
  paired closed early; a refused scan was never asked again; a question with no surface or on a
  removed output was never cancelled; a page opened by a question started a scan; automatic
  cancels hid the failure note) and 3 smaller ones, all fixed. Round 2 found 1 defect (a refused
  scan swallowed the next page's opening), fixed and tested by the session, and 5 smaller
  findings, deferred below. `/simplify` by the session: one helper reused, one method renamed
  to say it marks.

## Limits

- No nest, no smoke and no run of the shell in the session: nothing was seen on a screen.
- No real BlueZ and no real agent. Pairing a phone and a keyboard, battery, a pairing started
  from the device and blueman's removal are the author's row `VAL-CEL-I-027`.
- The shell's agent asks to be BlueZ's default when the shell starts. While blueman runs, the
  shell takes that role from it (ADR 0029, amendment of 2026-12-03).
- `App::pairing_event` and the agent's start have no test: `App` has no seam for a
  `RuntimeCtl`. The Island side and `Islands::take_openings` are tested.
- Differences from the preview: an incoming question opens the Island's own Bluetooth page,
  not the bar piece's sheet.

## Follow-up

- An automatic cancel of a passkey step, and a pairing step closed because its row vanished,
  still set the person's cancel mark, so a later failure of that pairing shows no note.
- A new question of a device whose step is open, arriving while it cannot be shown, is dropped
  and the old step stays.
- With a sheet queued behind a closing page, a question that opens the Bluetooth page drops that
  queue.
- A passkey step of a device that re-pairs while listed as paired does not close by itself.
- `cuprita-core`'s `AgentAnswer` derives `Debug` with the PIN inside; nothing prints it today.

- Discovery stops after 60 s, not when the sheet closes: the domain has no action that stops
  it.
- A question that arrives while another sheet is open is cancelled instead of waiting.
- An Island removed with a pairing step open (its output gone) cancels nothing; BlueZ's own
  timeout ends the request.

## Landing

- **Base revision:** `ece31734301099cb15cb1646b90cda323cd3ccca`
- **Tier:** large (milestone, 6 zones: celestina-rs/crates/celestina-shell, celestina/src/app, celestina/src/connectivity, celestina/src/copy, celestina/src/island, celestina/src/main)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier large, full smoke, manifest source_fingerprint sha256:9690c4d23dd170c5af9779752584d589392dadbe2cd56ca660066ddf664d5821, verification_fingerprint sha256:41c064a2a8a3234909becc0b726754dc5408dcf62b430f17fc59266402282c3a; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:9abd51302934755825ed12a8681cae871e7a58c138d5d1e425eceb5b0d3bd3e8, verification_fingerprint sha256:d8cc99f64e40e054415a819e225b306f4122d2044183f93d907aacfcbf395464
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
