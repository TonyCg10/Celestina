# Siderita — local contract

This file inherits the root [`AGENTS.md`](../AGENTS.md) in full. It only adds
Siderita constraints; it cannot relax the root or grant authority.

## Required context

- [README.md](README.md), [STATUS.md](STATUS.md), [ROADMAP.md](ROADMAP.md), and
  [VALIDATION.md](VALIDATION.md)
- [Content activation](../docs/contracts/content-activation.md)
- [Production artifacts](../docs/contracts/production-artifacts.md)
- [Architecture](../docs/standards/architecture.md)
- [Rust, C++, Qt, and QML](../docs/standards/rust-cpp-qt-qml.md) (its Rust rules)
- [Verification](../docs/standards/verification.md)
- [Visual design](../celestina-style/DESIGN.md) for visual changes

## Local boundary

- `src/` is the window and app on `celestina-app` (the Rust build, the only
  one since `SID-RUST-2`; the Qt build was deleted on 2026-12-19: do not
  recover it from the Git history). `parts/` holds the window's pieces,
  `model/` what needs no host. Pure file domain belongs in
  `celestina-rs/crates/siderita-*`; each package stays under the crate-size
  cap.
- Spanish copy lives only in `model/src/copy.rs`.
- IO, processes and D-Bus never run on the window loop. Workers publish only
  current snapshots and cancel/join deterministically.
- The process serves the portal's file chooser and `FileManager1` on the
  session bus. A process the bus started (`--portal`, `--file-manager`) never
  claims `org.celestina.Siderita`, or a launch would hand its folders to a
  hidden window.

## Content activation

- Space on editable text opens embedded Grafita; double-click or Enter opens
  standalone Grafita. `grafita-core` decides by bytes and encoding, never file
  extension.
- Space on image/video/audio opens minimal Fluorita; double-click or Enter opens
  standalone Fluorita on that item. Navigation consumes static artwork and does
  not construct the engine.
- Directories retain navigation; unsupported types retain Quick Look or the
  desktop handler. Never swap the two actions.
- Embedded modals own local state, block the folder and lower shortcuts,
  contain/restore focus, and publish only core/engine-confirmed state.

## Local verification

- `siderita/scripts/build-production.sh`
- `siderita/scripts/verify-production.sh`
- `siderita/scripts/status-production.sh`
- `python3 scripts/session-checks.py siderita`, once, when the code is finished

Isolated verification does not install the portal or alter `portals.conf`.
Closing a bug or milestone runs `complete-production.sh`, updating the author's
normal binary without recompilation. Wayland, blur, live portal routing,
physical keyboard, and AT-SPI belong in `VALIDATION.md`. Review ownership,
thread affinity, byte-exact path keys, and both integrated consumers.
