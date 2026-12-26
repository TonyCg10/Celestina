# Malaquita — local contract

This file inherits the root [`AGENTS.md`](../AGENTS.md) in full. It only adds
Malaquita's constraints; it cannot relax the root or grant authority.

## Required context

- [README.md](README.md), [STATUS.md](STATUS.md), [ROADMAP.md](ROADMAP.md), and
  [VALIDATION.md](VALIDATION.md)
- [The design](../docs/superpowers/specs/2026-12-24-malaquita-design.md) and
  [the plan](../docs/superpowers/plans/2026-12-25-malaquita-plan.md)
- [Production artifacts](../docs/contracts/production-artifacts.md)
- [Architecture](../docs/standards/architecture.md)
- [Rust](../docs/standards/rust.md)
- [Verification](../docs/standards/verification.md)
- [Visual design](../celestina-style/DESIGN.md) for visual changes

## Local boundary

- The window and the domain run as the user. Everything privileged is one
  operation of `malaquita-helper`, started through `pkexec`, with one polkit
  action per operation. The helper accepts only the closed set of operations
  of `malaquita-proto`; a free-form command is a defect.
- Never a partial upgrade: only `upgrade` refreshes the sync databases, in
  the same transaction that upgrades the system.
- Nothing is removed without the person seeing the list and the size first.
- No daemon, no cached credential, no `_keep` in the policy, no setuid file.
- Malaquita never imports a key, never edits `pacman.conf`, `paru.conf` or a
  mirror list, and never decides an AUR approval: Calisto records it.
- A test never opens `/var/lib/pacman`, `~/.cache/paru`, a Flatpak
  installation, `~/.local/state/calisto` or polkit: the tests use traits,
  scripts and temporary directories. `MALAQUITA_FAKE=1` runs the window on
  the scripted source.
- A development session never installs the helper package, never runs
  `makepkg`, and never restarts a service.

## Local verification

- `malaquita/scripts/build-production.sh`
- `malaquita/scripts/verify-production.sh`
- `malaquita/scripts/status-production.sh`

The helper has its own workspace: `cd malaquita-helper && cargo test`.
Closing a bug or milestone runs `malaquita/scripts/complete-production.sh`.
Real transactions, polkit and the installed helper belong in `VALIDATION.md`.
