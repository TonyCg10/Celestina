# Berilo

Celestina's browser: CEF drawn off-screen into a native interface, two
profiles with spaces, native modules, script packages and the Bitwarden vault
through rbw.

Written in Rust on the suite's toolkit. See the
[design](../docs/superpowers/specs/2026-12-20-berilo-design.md), the
[threat model](../docs/superpowers/specs/2026-12-20-berilo-threat-model.md) and
the [plan](../docs/superpowers/plans/2026-12-20-berilo-plan.md). The vault menu under
the key button has its own
[design](../docs/superpowers/specs/2026-12-28-berilo-vault-menu-design.md).

## Architecture

| Area | Responsibility |
|---|---|
| `../celestina-rs/crates/berilo-core` | The pure domain; no window |
| `engine/` | The seam over the system CEF; the only crate that links it |
| `src/` | The window, the views and the modules on `celestina-app` |
| `copy/` | The product copy (Spanish) |
| `web/` | What a page asks of its window, and the glance: state and views |
| `vault-io/` | The calls to `rbw` and the vault menu's model |
| `pinentry/` | The pinentry rbw asks for the master password and the own password |
| `rbw/` | The suite's `rbw` build and its patches |
| `../celestina-style` | Canonical visual tokens and assets, linked |
| `org.celestina.Berilo.desktop` | Desktop discovery and the web scheme handlers |

## Build and use

Berilo is its own workspace root with its own lockfile, built on the shell's
target. It links the system CEF (`/usr/lib/cef`); `.cargo/config.toml` points
`CEF_PATH` at `engine/cef-sistema/`.

```sh
scripts/build-production.sh
scripts/verify-production.sh
scripts/status-production.sh
scripts/complete-production.sh # canonical agent completion; updates ~/.local
```

Command line: `berilo [URL...] [--perfil ID] [--ventana-nueva]
[--exit-after SECONDS] [--metrics]`.

## Third-party data

- The address bar's list of known sites (`celestina-rs/crates/berilo-core/data/known-sites.txt`) is
  the head of the [Majestic Million](https://majestic.com/reports/majestic-million) by Majestic-12
  Ltd, licensed [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

## Project documents

- [Current status](STATUS.md)
- [Implementation roadmap](ROADMAP.md)
- [Author validation](VALIDATION.md)
- [Local agent delta](AGENTS.md)
