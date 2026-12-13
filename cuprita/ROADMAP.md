# Cuprita implementation roadmap

- **Status:** active
- **Active implementation checkpoint:** CUP-3
- **Related author validation:** `VAL-CR-C` to `VAL-CR-H` in
  [VALIDATION.md](VALIDATION.md), passed on 2026-12-12 (they did not block)
- **Rewrite:** Cuprita in Rust, approved 2026-12-11; its last unit, `CUP-4-SQ`, lands the switch and the removal of the Qt build (`CUP-4`): [plan](../docs/superpowers/plans/2026-12-11-cuprita-rust-plan.md)

## Hypothesis and tangible outcome

One window can replace nm-applet, Blueman and pavucontrol when each backend
sits behind a trait with a fake, so the whole surface is testable in the
session and the author's live check is only the last mile.

## Scope

| Unit | Outcome |
|---|---|
| AUD-1-P (`suite`) | Registration, with the skeleton and the 0.1.0 baseline |
| CUP-1-A | Skeleton: crate stub, window with the three-section strip and empty pages, scripts, documents |
| CUP-1-B | `cuprita-core`: models, the three traits, fakes, pure logic; controllers and models over the fakes |
| CUP-1-C | Red: the NetworkManager client and its page |
| CUP-1-D | Bluetooth: the BlueZ client, the pairing agent and its page |
| CUP-1-E | Audio: the binding spike, the PipeWire client and its page |
| CUP-1-F | Exit: glass, keyboard and screen-reader pass; its landing publishes 1.0.0 |
| CUP-1-G | The final review's fix wave, before the author's live checks |

## Exclusions

- Editing connection profiles, hotspots, mobile broadband, Bluetooth file
  transfer, audio graph routing, a tray or indicator, notifications, and any
  shell integration.

## Build order

CUP-1-A to CUP-1-I are done and 1.0.0 is published; CUP-1 closed on
2026-11-25 and its plan is archived.

| Unit | Status | Dependency | Implementation result | Agent evidence |
|---|---|---|---|---|
| CUP-1-A | done | none | crate stub, application skeleton, strip, scripts, documents (landed within AUD-1-P) | guards |
| CUP-1-B | done | CUP-1-A | core models, traits, fakes; controllers over the fakes | `cargo test` |
| CUP-1-C | done | CUP-1-B | NetworkManager client and the Red page | `scripts/verify-production.sh` |
| CUP-1-D | done | CUP-1-B | BlueZ client, pairing agent and the Bluetooth page | `scripts/verify-production.sh` |
| CUP-1-E | done | CUP-1-B | PipeWire client and the Audio page | `scripts/verify-production.sh` |
| CUP-1-F | done | CUP-1-C, CUP-1-D, CUP-1-E | keyboard and accessibility pass, glass and motion check; its landing published 1.0.0 | the Qt build's QML tests (since removed), [exit](docs/evidence/2026-10-08-exit.md) |
| CUP-1-G | done | CUP-1-F | the final review's fixes: NetworkManager call timeout, Spanish notices for D-Bus and `wpctl` errors, no audio poll while `pw-mon` runs, passphrase length, WEP label | `cargo test -p cuprita-core`, [final review](docs/evidence/2026-10-08-final-review.md) |

## CUP-2 (closed 2026-12-01)

CUP-2 moves the pure `wpctl status` parser into `cuprita_core::wpctl_status`,
outside the `wpctl` feature, so the shell can reuse it. No behaviour change.
Its plan is archived: [wpctl-status](docs/plans/archive/2026-11-25-wpctl-status.md).

## CUP-3 (active)

CUP-3 adds to `cuprita-core` the NetworkManager functions the shell's network
sheet needs: joining a hidden network, entering a saved network's secret
again, the connectivity state and a scan request. Cuprita's window does not
change. Plan: [nm-shell](docs/plans/active/2026-12-01-nm-shell.md).

## CUP-4 (closes with CUP-4-SQ)

CUP-4 rewrote the window in Rust on `celestina-app` (units SET, IMG, R1 to R5,
V and SQ of the plan). `CUP-4-SQ` makes the Rust package the installed
`cuprita` once deployed, and deletes the Qt build. The units are in the suite's ledger,
[`cel-tracks-docs`](../docs/plans/active/2026-11-25-cel-tracks-docs.md), and
`CUP-4-R2`, `CUP-4-R3` and `CUP-4-V` in
[nm-shell](docs/plans/active/2026-12-01-nm-shell.md).

## Implementation exit

`scripts/complete-production.sh` succeeds and the installed binary manages
network, Bluetooth and audio on the author's machine.

## Later

Carried from the Qt build's list, for what lives in `cuprita-core`; not
rechecked against the Rust window by `CUP-4-SQ`.

- A stream whose link `pw-link` cannot name falls back to guessing its
  output from the node nickname, so the wrong output may be shown for it.
- A Bluetooth call that BlueZ never answers holds the section for up to
  90 s (one timeout per connection in zbus).
- An access point's signal is refreshed only on NetworkManager's change
  signals, not on a timer, so bars may lag between scans.
- `pw-mon` is not tied to Cuprita's death by `PR_SET_PDEATHSIG`; a killed
  Cuprita leaves it until its next write.

## Closed evidence

- CUP-1-B: [domain](docs/evidence/2026-10-08-domain.md)
- CUP-1-C: [network](docs/evidence/2026-10-08-network.md)
- CUP-1-A: [skeleton](docs/evidence/2026-10-08-skeleton.md)
- CUP-1-D: [Bluetooth](docs/evidence/2026-10-08-bluetooth.md)
- CUP-1-E: [audio](docs/evidence/2026-10-08-audio.md)
