# Siderita status

- **Updated:** 2026-12-19
- **Implementation:** Siderita is written in Rust on `celestina-app`; the Qt
  build was removed in `SID-RUST-2` (do not recover it from the Git history).
  The Qt era's status, with its closed units and planned debt, is in
  [the Qt status history](docs/history/status-qt-build-through-2026-12-19.md).
- **Author validation:** `VAL-SID-RUST-1` to `-6` in
  [VALIDATION.md](VALIDATION.md), all pending: the switch came before them, on
  the author's word.

## Current checkout truth

- The package `siderita` (binary `siderita`, app id `org.celestina.Siderita`)
  is a workspace of three packages: the window and app (`src/`), the host-free
  model (`model/`) and the window's parts (`parts/`), on `celestina-app` and
  `celestina-media`. File rules stay in `celestina-rs/crates/siderita-*`.
- The process serves `org.freedesktop.impl.portal.desktop.celestina` (the
  file chooser) and `org.freedesktop.FileManager1` on the session bus.
  `deploy-production.sh` installs the portal file and the two D-Bus service
  files; they start `siderita --portal` and `siderita --file-manager`, which
  never claim the activation name and keep the main window hidden until a
  `FileManager1` request names a folder.
- Suite conventions ([ADR 0012](../docs/decisions/0012-suite-conventions.md)):
  one window per session on `org.celestina.Siderita`; «Abrir en» and a second
  launch reach a running Grafita, Fluorita, Calcita or Hematita through
  `org.celestina.Application1`.

## Planned implementation debt

- `SID-H1-D`: write `DeletionDate` in local time and order the Trash listing by
  instant, once `celestina-core` owns a local-time facility (see the history).
- Parked toolkit gaps of the Rust build: text tracking, italic and Medium
  weight (`SID-RUST-1` evidence).

## Blockers

None recorded.
