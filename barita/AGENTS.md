# Barita — local contract

This file inherits the root [`AGENTS.md`](../AGENTS.md) in full. It only adds
Barita's constraints; it cannot relax the root or grant authority.

## Required context

- [README.md](README.md), [STATUS.md](STATUS.md), [ROADMAP.md](ROADMAP.md), and
  [VALIDATION.md](VALIDATION.md)
- [The design](../docs/superpowers/specs/2026-12-24-barita-design.md) and
  [the plan](../docs/superpowers/plans/2026-12-24-barita-plan.md)
- [Production artifacts](../docs/contracts/production-artifacts.md)
- [Architecture](../docs/standards/architecture.md)
- [Rust](../docs/standards/rust.md)
- [Verification](../docs/standards/verification.md)
- [Visual design](../celestina-style/DESIGN.md) for visual changes

## Local boundary

- Barita is the window of Calisto, the author's security centre, which lives
  in its own repository and never depends on Celestina. Barita depends on no
  Calisto crate either: `celestina-rs/crates/calisto-client` has its own
  serde types for Calisto's local protocol and keeps copies of its fixtures,
  at the Calisto commit its `README.md` names.
- `src/` is the application value and most pages; `parts/` holds what the
  pages share, with Permisos and Inicio. Each package stays under the
  crate-size cap, and the checks run with `--workspace` to reach both.
- Spanish copy lives only in `parts/src/copy.rs` and, for the isolation
  profiles and AppImages, `parts/src/copy_profiles.rs`.
- Every page renders what `calisto-client` reports and nothing else. A page
  never opens a file, a socket or a process; permissions change only through
  Calisto's `act` and `undo`.
- A test never opens the real `calisto.sock`, `~/.local/share/flatpak` or
  `~/.local/state/calisto`. `BARITA_FAKE=1` runs the window on the fake
  source, and the tests use it.
- A development session never installs Barita and never restarts Calisto.

## Local verification

- `barita/scripts/build-production.sh`
- `barita/scripts/verify-production.sh`
- `barita/scripts/status-production.sh`

Closing a bug or milestone runs `barita/scripts/complete-production.sh`.
Real windows, Flatseal and the installed Calisto belong in `VALIDATION.md`.
