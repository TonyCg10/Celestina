# Turmalina — local contract

This file inherits the root [`AGENTS.md`](../AGENTS.md) in full. It only adds
Turmalina's constraints; it cannot relax the root or grant authority.

## Required context

- [README.md](README.md), [STATUS.md](STATUS.md), [ROADMAP.md](ROADMAP.md), and
  [VALIDATION.md](VALIDATION.md)
- [The design](../docs/superpowers/specs/2026-12-24-turmalina-design.md) and
  [the plan](../docs/superpowers/plans/2026-12-24-turmalina-plan.md)
- [Production artifacts](../docs/contracts/production-artifacts.md)
- [Architecture](../docs/standards/architecture.md)
- [Rust](../docs/standards/rust.md)
- [Verification](../docs/standards/verification.md)
- [Visual design](../celestina-style/DESIGN.md) for visual changes

## Local boundary

- Turmalina is the suite's hub for peripherals. It replaces Solaar.
- The pure crates `turmalina-core`, `turmalina-hidpp`, `turmalina-dualsense`
  and `turmalina-buds` do no IO; protocol crates take a transport trait and
  are tested with recorded frames.
- `celestina-rs/crates/turmalinad` does every device's IO, the actions and
  the bus. `src/` is the window and talks to the daemon only through
  `turmalina-client`.
- A test never opens `/dev/hidraw*`, `/dev/uinput`, a Bluetooth socket, the
  session or system bus, `$NIRI_SOCKET`, `/sys` or `/proc`.
- A development session never runs `turmalinad` or `turmalina` against the
  real session and never writes to a device.
- Solaar, logiops, `dualsensectl`, the kernel's `hid-playstation.c` and
  GalaxyBudsClient are read for protocol facts only; no line is copied or
  translated, and a fact taken from one is cited by project and file.

## Local verification

- `turmalina/scripts/build-production.sh`
- `turmalina/scripts/verify-production.sh`
- `turmalina/scripts/status-production.sh`

Closing a bug or milestone runs `turmalina/scripts/complete-production.sh`.
Real devices on the session belong in `VALIDATION.md`.
