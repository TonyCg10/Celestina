# Cuprita — local contract

This file inherits the root [`AGENTS.md`](../AGENTS.md) in full. It only adds
Cuprita constraints; it cannot relax the root or grant authority.

## Required context

- [README.md](README.md), [STATUS.md](STATUS.md), [ROADMAP.md](ROADMAP.md), and
  [VALIDATION.md](VALIDATION.md)
- [The design](../docs/superpowers/specs/2026-10-08-cuprita-design.md)
- [Production artifacts](../docs/contracts/production-artifacts.md)
- [Architecture](../docs/standards/architecture.md)
- [Rust, C++, Qt, and QML](../docs/standards/rust-cpp-qt-qml.md) (its Rust rules)
- [Verification](../docs/standards/verification.md)
- [Visual design](../celestina-style/DESIGN.md) for visual changes

## Local boundary

Cuprita follows the template of [Rust applications](../docs/standards/architecture.md#rust-applications).

- `celestina-rs/crates/cuprita-core` is the only owner of the domain: the
  models, the three backend traits (network, Bluetooth, audio), their fakes and
  the pure logic. It has no Qt and no D-Bus in the trait layer.
- `src/` owns the window: one `App` value, one model per section, a worker
  thread per backend and the adapters of the real clients. Its views are built
  from `celestina-app`'s controls. A view never calls a bus, spawns a process
  or decides what a state means.
- No blocking IO on the window's loop: every D-Bus or PipeWire call runs on a
  worker and reports back as a message through `celestina_app::Sender`.
- The window writes the suite's appearance file and `shell.json` only through
  `celestina-settings`' writers.
- Privilege: Cuprita never runs as root and never keeps a secret. A Wi-Fi
  password is passed inside the activation call to NetworkManager and dropped
  (it travels in a buffer wiped on drop); a Bluetooth code goes straight to
  BlueZ through the pairing agent; polkit prompts in its own window.
- The Qt shell (`celestina-qt/`, `celestina-shell-core`) was removed from the
  tree (AGENTS.md "Halted projects"); do not recover or reuse its code from
  the Git history, however similar. Cuprita has no tray, indicator or daemon.

## Local verification

`python3 scripts/session-checks.py cuprita`, from a session worktree's root,
runs `cargo fmt --all -- --check`, `cargo clippy --all-targets --locked -- -D
warnings` and `cargo test --locked` from `cuprita/`; run it once, when the
code is finished (root `AGENTS.md`, "Compile rules").

- `cuprita/scripts/build-production.sh`
- `cuprita/scripts/verify-production.sh`
- `cuprita/scripts/status-production.sh`

Verification exercises the canonical release artifact without touching the
installed binary. It runs `cargo fmt`, `clippy` (in release) and the tests of
the package (in the dev profile, in the shell's `celestina/target/tests`) and of
`cuprita-core`; the window's smoke is the `cuprita` phase of the shell's
(`celestina/scripts/smoke/cuprita.sh`), which only a verification of the
`celestina` project runs: a landing that touches only `cuprita/` does not run
it. Before landing such a change, build the shell and its lock binaries in a
private target directory and run, from `celestina/`,
`sh scripts/smoke.sh --binary PATH/debug/celestina --only cuprita`. Closing a bug or milestone runs
`cuprita/scripts/complete-production.sh`. Live Wi-Fi, Bluetooth and audio
checks belong in `VALIDATION.md`.
