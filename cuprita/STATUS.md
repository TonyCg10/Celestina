# Cuprita status

- **Updated:** 2026-12-31
- **Version:** 1.1.0
- **Implementation:** `CEL-I-077` adds the Arranque section (Ctrl+6): the
  niri fallback copies, from `cuprita_core::boot`; not yet seen on screen:
  [plan](../docs/superpowers/plans/2026-12-31-cuprita-arranque.md).
- **Implementation:** CUP-4 (Cuprita in Rust) closes with unit `CUP-4-SQ`. Its
  landing removes the Qt build, and its deployment installs the Rust package as
  `cuprita`; the author passed `VAL-CR-C` to `VAL-CR-H` in his real session on 2026-12-12:
  [plan](../docs/superpowers/plans/2026-12-11-cuprita-rust-plan.md),
  [evidence](../docs/evidence/2026-12-12-cup-4-sq.md).
- **Implementation:** CUP-3 (NetworkManager functions for the shell's network
  sheet, no change to Cuprita's window) is active:
  [plan](docs/plans/active/2026-12-01-nm-shell.md).
- **Implementation:** CUP-2 and CUP-1 are closed with their plans archived
  (`docs/plans/archive/`).
- **Author validation:** `VAL-CEL-I-077` pending. `VAL-CR-C` to `VAL-CR-H` passed; the Qt
  rows `VAL-C` to `VAL-F` are obsolete ([VALIDATION.md](VALIDATION.md)).

## Current checkout truth

- Cuprita is one Rust package at the project root: the package `cuprita`, the
  binary `cuprita`, a library of modules the tests exercise and a `main.rs`
  that reads the arguments (`--exit-after SECONDS`, `--metrics`,
  `--log-sections`) and runs the window. It has its own Cargo workspace and
  lockfile and depends by path on `celestina/crates/*` (the window host,
  controls, painter, image decoding) and `celestina-rs/crates/*`.
- Once `CUP-4-SQ` is deployed, the installed `cuprita` is the Rust build; the desktop entry
  `org.celestina.Cuprita.desktop` and the shell's `PATH` lookup are unchanged.
  The single instance is `org.celestina.Cuprita` (the shared constant
  `celestina_core::activation::CUPRITA`), which is also the window's app id: a
  second launch raises the running window.
- The window: a side list of sections (a rail of icons when narrow), a top bar
  with the section's name and a status line, and a content column. The
  sections are Red (Ctrl+1), Bluetooth (Ctrl+2), Audio (Ctrl+3) and Apariencia
  (Ctrl+4). A worker thread per backend keeps the domain crates' blocking calls
  off the loop. `CUPRITA_FAKE=1` selects the scripted backends of
  `cuprita-core`.
- Red: Wi-Fi and airplane switches, the connection in use, the networks with
  signal bars (join, leave, forget), a VPN row with its own switch and the
  password dialog on a `SecretInput` (8 to 63 bytes or 64 hex digits).
  Bluetooth: the adapter switch, search, paired and nearby devices, a menu per
  device; the shell's agent asks for a pairing's code. Audio: output and input selects, volume with the 100 % mark
  and mute, a row per application, the card profile. Apariencia: text size,
  reduced motion (disabled when the environment forces it), the wallpaper tint,
  the wallpaper folder as a typed path with a thumbnail grid, an image per
  output and the fit, written through `celestina-settings`. Evidence per
  section: `docs/evidence/2026-12-12-cup-4-r2.md` (Audio), `-r3` (Bluetooth);
  suite evidence for the rest (`../docs/evidence/2026-12-12-cup-4-r4.md`,
  `-r5.md`).
- The shell's smoke has a `cuprita` phase that starts the built window in a
  nested niri the way the shell does, drives two sections and a second launch
  (`celestina/scripts/smoke/cuprita.sh`).
- The Qt build, its QML, its tests and the CXX-Qt dependencies are removed from the tree by `CUP-4-SQ`.

## Blockers

None recorded.
