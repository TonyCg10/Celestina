# Pirita — local contract

This file inherits the root [`AGENTS.md`](../AGENTS.md) in full. It only adds
Pirita's constraints; it cannot relax the root or grant authority.

## Required context

- [README.md](README.md), [STATUS.md](STATUS.md), [ROADMAP.md](ROADMAP.md), and
  [VALIDATION.md](VALIDATION.md)
- [The design](../docs/superpowers/specs/2026-12-20-pirita-design.md) and
  [the plan](../docs/superpowers/plans/2026-12-20-pirita-plan.md)
- [Production artifacts](../docs/contracts/production-artifacts.md)
- [Architecture](../docs/standards/architecture.md)
- [Rust](../docs/standards/rust.md)
- [Verification](../docs/standards/verification.md)
- [Visual design](../celestina-style/DESIGN.md) for visual changes

## Local boundary

- Pirita is the suite's centre for Windows games and programs outside Steam.
  It replaces Bottles, ProtonPlus and a loose winetricks.
- `celestina-rs/crates/pirita-core` is the only owner of the pure domain. It
  has no window.
- `celestina-rs/crates/pirita-io` owns the host IO: bounded children, copies,
  downloads, extraction, Wine, winetricks, the `bwrap` sandbox and the evdev
  gamepad reader (`pad`; its glyphs stay in `pirita`), the cover worker's engine
  (`covers`), the watcher's host side (`watch`) and the tray item with its
  own private D-Bus connection (`tray`). It depends
  on `pirita-core`, never on `pirita` or a toolkit crate.
- `src/` owns the rest of D-Bus, Wayland, the watcher's processes and the views,
  on `celestina-app`.
- No blocking IO on the UI thread. Processes are started without a shell and
  with an explicit argv.
- The Qt shell (`celestina-qt/`, `celestina-shell-core`) was removed from the
  tree (AGENTS.md "Halted projects"); do not recover or reuse its code from
  the Git history.

## Local verification

- `pirita/scripts/build-production.sh`
- `pirita/scripts/verify-production.sh`
- `pirita/scripts/status-production.sh`

Closing a bug or milestone runs `pirita/scripts/complete-production.sh`.
Real games on the session belong in `VALIDATION.md`.
