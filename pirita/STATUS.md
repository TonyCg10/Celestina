# Pirita status

- **Updated:** 2026-12-20
- **Implementation:** `PIR-1` code complete on `unit/suite/PIR-1`, waiting
  for its landing: domain, launch plan, catalogue, IO adapters, watcher,
  gamepad, window, runners and components, Bottles import, console mode and
  control centre.
- **Author validation:** `VAL-PIR-1` to `VAL-PIR-9` pending; nobody has run
  Pirita against the session yet, so no screen of it has been seen.
- **Known gaps:** no list view (1B); "Ir al juego" in console mode only
  leaves console mode.

## Current checkout truth

- One Rust package `pirita` (`org.celestina.Pirita`, binary `pirita`) and the
  pure crate `pirita-core` (bottles, programs, inherited settings, Bottles
  import, launch plan, catalogue).
- Command line: `--consola`, `--run PROGRAM-ID [--secundario N]`,
  `--exit-after`, `--metrics`.
