# Pirita status

- **Updated:** 2026-12-24
- **Implementation:** `PIR-1` landed (ed63cd7a). `PIR-2` code complete on
  `unit/suite/PIR-2`, waiting for its landing: every Wine process runs
  inside `bwrap`, with the «AISLAMIENTO» block and the folders dialog.
- **Author validation:** `VAL-PIR-1` to `VAL-PIR-16` pending; nobody has run
  Pirita against the session yet, so no screen of it has been seen.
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
- Command line: `--consola`, `--run PROGRAM-ID [--secundario N]`,
  `--exit-after`, `--metrics`.
