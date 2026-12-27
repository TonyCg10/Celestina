# Pirita status

- **Updated:** 2026-12-27
- **Implementation:** `PIR-1` to `PIR-7`; see the ledger.
- **Author validation:** `VAL-PIR-1` to `VAL-PIR-32` in `VALIDATION.md`.
- **Known gaps:** no list view (1B); "Ir al juego" in console mode only
  leaves console mode. Two programs of one bottle running at
  the same time sit in two PID namespaces around one `wineserver`
  (`VAL-PIR-15`). Hidden home folders (`~/.wine`, `~/.local/share/Steam`)
  and system folders cannot be shared, so a game installed there runs
  without its folder.

## Current checkout truth

- One Rust package `pirita` (`org.celestina.Pirita`, binary `pirita`) and the
  pure crate `pirita-core` (bottles, programs, inherited settings, Bottles
  import, launch plan, catalogue, the sandbox's folder rules and `bwrap`
  arguments), and `pirita-io` (the host IO and the sandbox runner).
- Command line: `--consola`, `--run PROGRAM-ID`,
  `--exit-after`, `--metrics`.
