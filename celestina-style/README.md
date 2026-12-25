# CelestinaStyle

The visual data the Celestina suite shares: tokens, fonts and icons. Rust
crates and deploy scripts read it; there is no Qt, QML or C++ here (retired on
2026-12-20 by `QT-RETIRE-1`).

## User contract

- The package supplies the semantic tokens, embedded icons and fonts (Geist for
  the interface, Geist Mono for code).
- Flat graphite in four levels, with a hairline that grows stronger with the
  level, is the accepted visual direction for a pointer-driven desktop
  ([ADR 0014](../docs/decisions/0014-suite-identity.md)); [DESIGN.md](DESIGN.md)
  owns that durable contract.
- Applications own responsive layout and product workflows. The package never
  owns application state, Niri integration, D-Bus or filesystem policy.

## Architecture

| Area | Responsibility |
|---|---|
| `tokens.toml` | Every colour and number of the style as data; carries the package `version` |
| `scripts/gen-tokens.py` | Writes the Rust `celestina-tokens` crate's `generated.rs`; `--check` fails both verifies on drift |
| `scripts/check-contrast-contract.py` | Contrast floors of the composited tokens over hostile backdrops |
| `fonts/`, `icons/` | Geist fonts and the vendored Lucide and Phosphor icons and Kenney's Input Prompts pad glyphs (`pad-*`, CC0, `LICENSE-kenney.txt`), embedded with `include_bytes!` by `celestina-paint`, `celestina-lock` and read by the greeter and deploy scripts |
| `scripts/sync-lucide-icons.sh` | Re-vendors the pinned Lucide glyphs |

## Build and use

```sh
scripts/build-production.sh
scripts/verify-production.sh
scripts/status-production.sh
```

The first command checks the data files exist; the second runs
`gen-tokens.py --check` and the generator and contrast tests; status reports
whether the verification seal still matches the current inputs. The package is
not deployable. When a shared change affects an application, run every affected
consumer's registered `complete-production.sh`.

## Project documents

- [Current status](STATUS.md)
- [Implementation roadmap](ROADMAP.md)
- [Author validation](VALIDATION.md)
- [Local agent delta](AGENTS.md)
- [Visual design contract](DESIGN.md)
- [Roadmap history through 2026-08-03](docs/history/roadmap-through-2026-08-03.md)
