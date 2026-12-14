# Hematita — local contract

This file inherits the root [`AGENTS.md`](../AGENTS.md) in full. It only adds
Hematita constraints; it cannot relax the root or grant authority.

## Required context

- [README.md](README.md), [STATUS.md](STATUS.md), [ROADMAP.md](ROADMAP.md), and
  [VALIDATION.md](VALIDATION.md)
- [The design](../docs/superpowers/specs/2026-09-21-hematita-design.md)
- [Production artifacts](../docs/contracts/production-artifacts.md)
- [Architecture](../docs/standards/architecture.md)
- [Rust, C++, Qt, and QML](../docs/standards/rust-cpp-qt-qml.md) (its Rust rules)
- [Verification](../docs/standards/verification.md)
- [Visual design](../celestina-style/DESIGN.md) for visual changes

## Local boundary

- `celestina-rs/crates/hematita-core` is the only owner of `/proc` and `/sys`
  parsing, rate computation between samples and the history ring. It takes
  text and answers typed values or typed errors; it opens files only in
  `usage` (the walk, the duplicate confirmation and the guarded deletion),
  never from the window's thread.
- Permanent deletion exists only in `hematita-core::usage::remove` and is
  called only from `hematita-engine/src/storage_actions.rs`; it refuses the scanned root, anything
  outside it, any mount root and any symlinked component, re-validates
  device and inode, walks descriptors with `O_NOFOLLOW` and removes with
  `unlinkat`, refusing an inner mount before anything is removed.
- `celestina-rs/crates/hematita-engine` owns the sampling thread, the
  snapshot it publishes, the load thresholds, the signal gate, the unit
  actions, the privilege path and the storage workers; it has no toolkit.
  `src/` is the window over it on `celestina-app`; a view never reads a
  file, spawns a process or decides what "high" means. The Qt build was
  deleted on 2026-12-13 (unit Q of the Rust plan): do not recover it from
  the Git history.
- The Qt shell (`celestina-qt/`, `celestina-shell-core`) was removed from the
  tree (AGENTS.md "Halted projects"); do not recover or reuse its code from
  the Git history, however similar.
- Absence is a state: a source that cannot be read leaves its section of the
  snapshot unavailable with a reason while the others keep publishing. Every
  row carries its own state and its own typed reason, and the page composes
  the sentence.
- Per-process network throughput is out of scope for every phase (the kernel
  does not expose it without root or eBPF); per-process disk IO exists only
  for the user's own processes.
- A signal is sent only by `hematita_engine::signal::send`, after
  `signal::gate`, by one of two paths: the user's own process is signalled
  directly through `rustix`; somebody else's is asked for by
  `hematita-engine/src/privilege.rs`, which runs `pkexec /usr/bin/kill` with a
  fixed argument shape and blocks, so a window calls it on a worker thread.
  The gate — the PID must be one the latest snapshot lists, and `/proc` must
  still show the start time and owner it showed then — runs when the person
  confirms, before any polkit prompt; a PID reused while that prompt stands
  is not caught. Neither path ever touches PID 1 or this process.
- A unit is started, stopped or restarted only by
  `hematita_engine::units::act`: a `.service` or `.socket` the latest listing
  of that manager carries, on its bus, under the watchdog, through polkit on
  the system bus.
- Sensor values and limits come from hwmon files alone; the chip's own
  `crit` decides the thermal load through the thresholds in `publish.rs`;
  no alert, no fan control.
- Privilege follows [ADR
  0010](../docs/decisions/0010-one-shot-privilege-through-polkit.md):
  one-shot, polkit-mediated, `pkexec` spelled only in
  `hematita-engine/src/privilege.rs`, every outcome typed; no agent is Hematita's to provide.

## Local verification

`python3 scripts/session-checks.py hematita`, from a session worktree's root,
runs `cargo fmt --all -- --check`, `cargo clippy --all-targets --locked -- -D
warnings` and `cargo test --locked` from `hematita/`; run it once, when the
code is finished (root `AGENTS.md`, "Compile rules").

- `hematita/scripts/build-production.sh`
- `hematita/scripts/verify-production.sh`
- `hematita/scripts/status-production.sh`

Verification exercises the canonical release artifact without touching the
installed binary. The window's smoke is the `hematita` phase of the shell's
(`celestina/scripts/smoke/hematita.sh`), which only a verification of the
`celestina` project runs; before landing a change to `hematita/` alone, run,
from `celestina/`, `sh scripts/smoke.sh --binary PATH/debug/celestina --only
hematita`. Closing a bug or milestone runs
`hematita/scripts/complete-production.sh`. Graph smoothness, idle cost,
keyboard and assistive-technology checks belong in `VALIDATION.md`.
