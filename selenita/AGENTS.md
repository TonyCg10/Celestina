# Selenita — local contract

This file inherits the root [`AGENTS.md`](../AGENTS.md) in full. It only adds
Selenita's constraints; it cannot relax the root or grant authority.

## Required context

- [README.md](README.md), [STATUS.md](STATUS.md), [ROADMAP.md](ROADMAP.md), and
  [VALIDATION.md](VALIDATION.md)
- [The design](../docs/superpowers/specs/2026-10-09-reading-and-capture-design.md),
  §1–§3 and §5
- [Production artifacts](../docs/contracts/production-artifacts.md)
- [Architecture](../docs/standards/architecture.md)
- [Rust](../docs/standards/rust.md)
- [Verification](../docs/standards/verification.md)
- [Visual design](../celestina-style/DESIGN.md) for visual changes

## Local boundary

- `celestina-rs/crates/selenita-core` is the only owner of the domain:
  capture targets and geometry, output file names, the history, the niri IPC
  client, the argv of `grim`, `slurp` and `wl-copy`, and the recording
  pipeline and its state machine. It has no toolkit.
- `celestina-rs/crates/selenita-engine` owns what runs without a window: the
  capture and recording workers and their recorders, the ScreenCast portal
  client, the output chooser, the Fluorita hand-off of the corner preview and
  the command line grammar. It has no toolkit. `src/` is the window over it
  on `celestina-app`: state and views; a view never decides what a target, a
  file or a history entry means. The Qt build was deleted in SEL-RUST-3: do
  not recover it from the Git history.
- One main window, and beside it the corner preview of the latest result, a
  layer surface of the app's own (it needs no niri rule). The recording's
  only sign is the shell's capsule (`celestina/src/recording/`), which reads
  `State` and `Elapsed` of `org.celestina.Selenita1`; Selenita has no
  recording window. Activation goes through `celestina_core::activation`:
  `Activate` raises, `Open` is ignored, and a file argument never triggers
  anything; `Adopt` on `org.celestina.Selenita1` hands back a file another
  application wrote, and `--open-capture <path>` (`OpenCapture` on the same
  interface) shows the corner preview of a `.png` in the captures folder
  (`preview::open_capture`) and adds it to the history as `Adopt` does. A PNG
  over the shared decoder's bounds is scaled for show by `selenita/src/pictures.rs`
  and never rewritten. The appearance comes from the suite's appearance file,
  which `celestina-app` follows. No private copy of either.
- No blocking IO on the window's thread: child processes, the portal, files
  and the history run on the engine's workers and report back through the
  app's message loop.
- `SELENITA_FAKE=1` routes every external tool (niri, `grim`, `slurp`,
  `wl-copy`, the portal, GStreamer) to fakes; tests and the smoke run with it.
  A real capture or recording on the session is never run by an agent.
- The Qt shell (`celestina-qt/`, `celestina-shell-core`) was removed from the
  tree (AGENTS.md "Halted projects"); do not recover or reuse its code from
  the Git history.

## Local verification

`python3 scripts/session-checks.py selenita`, from a session worktree's root,
runs `cargo fmt --all -- --check`, `cargo clippy --all-targets --locked -- -D
warnings` and `cargo test --locked` from `selenita/`; run it once, when the
code is finished (root `AGENTS.md`, "Compile rules").

- `selenita/scripts/build-production.sh`
- `selenita/scripts/verify-production.sh`
- `selenita/scripts/status-production.sh`

Verification exercises the canonical release artifact without touching the
installed binary. The window's smoke is the `selenita` phase of the shell's
(`celestina/scripts/smoke/selenita.sh`), which only a verification of the
`celestina` project runs; before landing a change to `selenita/` alone, run,
from `celestina/`, `sh scripts/smoke.sh --binary PATH/debug/celestina --only
selenita`. Closing a bug or milestone runs
`selenita/scripts/complete-production.sh`. Real captures and recordings on
the session belong in `VALIDATION.md`.
