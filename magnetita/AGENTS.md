# Magnetita — local contract

This file inherits the root [`AGENTS.md`](../AGENTS.md) in full. It adds
constraints for `magnetita/` and its registered crates; it cannot relax the root
or grant authority.

## Required context

- [README.md](README.md), [STATUS.md](STATUS.md), [ROADMAP.md](ROADMAP.md), and
  [VALIDATION.md](VALIDATION.md)
- [Production artifacts](../docs/contracts/production-artifacts.md)
- [Architecture](../docs/standards/architecture.md)
- [Rust, C++, Qt, and QML](../docs/standards/rust-cpp-qt-qml.md) (its Rust rules)
- [Verification](../docs/standards/verification.md)
- [Visual design](../celestina-style/DESIGN.md) for visual changes

## Local boundary

- `magnetita/` is a thin client on `celestina-app` plus packaging. The Qt
  build was deleted on 2026-12-17 (`MAG-RUST-2`): do not recover it from the
  Git history. In `celestina-rs`, the
  wire belongs to `magnetita-proto`, the QUIC link to `magnetita-link`, the
  phone's side to `magnetita-mobile` (UniFFI for the Android app, with
  `magnetita-peer` as its shell stand-in), what both ends share to
  `magnetita-core` and `magnetita-net`, the Qt-free client code (bus calls,
  projections, pairing, send, mirror input) to `magnetita-client`, and the
  service to `magnetitad`.
- The UI requests actions and reflects only snapshots confirmed by
  `org.celestina.Devices1`; it does not maintain optimistic parallel truth.
- Blocking D-Bus never runs on the window loop. Owned workers run the
  actions; reads/watchers coalesce bursts and apply the latest snapshot. Every
  touched lifecycle gains deterministic shutdown.
- Evolve `org.celestina.Devices1` compatibly: preserve methods and extend
  `a{sv}` additively.
- Preserve the own wire's measured invariants: the phone dials and drives
  pairing by QR; a session runs under the id its pinned certificate gives;
  the link listens on UDP 1760 with 1200-byte datagrams and a 10 s
  keep-alive; phone-to-PC clipboard is manual because of the observed
  Android restriction. A session's loop never waits on the phone or on a
  desktop adapter: sends go through its writer, blocking adapters through
  their own thread.
- Treat network input, names, certificates, sizes, and payloads as hostile.
  Pairing needs explicit acceptance; `Forget` is a durable barrier and later
  results from the revoked source cannot publish.

## Service and deployment

Build and verify never stop `magnetitad`. `scripts/complete-production.sh` is
mandatory when closing a bug or milestone; it may stop an already-active service
once, copy the verified daemon, and restart it. It never enables an inactive
service. The Qt shell that consumed `magnetita-core`'s phone projection was
removed from the tree (AGENTS.md "Halted projects"), so a `magnetita-core`
change rebuilds no shell for it. Do not delete trust/configuration or force
re-pairing for verification.

## Local verification

`python3 scripts/session-checks.py magnetita`, from a session worktree's
root, once, when the code is finished. The window's smoke is the `magnetita`
phase of the shell's (`celestina/scripts/smoke/magnetita.sh`).

- `magnetita/scripts/build-production.sh`
- `magnetita/scripts/verify-production.sh`
- `magnetita/scripts/status-production.sh`
- Producer/consumer tests when D-Bus or protocol changes

Phone, pairing, mount, transfer, hardware, and Wayland tests belong in
`VALIDATION.md`; loopback does not replace them or keep implementation open.
Review network security, worker ownership and consumer compatibility.
