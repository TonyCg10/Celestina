# Grafita status

- **Updated:** 2026-12-18
- **Implementation:** the Rust window is the installed `grafita` since
  `GRA-RUST-2` (2026-12-18); the Qt build, `qml/`, `cpp/` and the KDE
  `syntax-highlighting` dependency are gone. No checkpoint is active.
- **Author validation:** `VAL-GRA-RUST-1` to `-5` passed on 2026-12-18; the
  rows written for the Qt window are obsolete. `VAL-GRA-METADATA` stays
  deferred. See [VALIDATION.md](VALIDATION.md).

## Current checkout truth

- Grafita is a Rust application on `celestina-app` (editor node, portal
  chooser with exported parent, `celestina-syntax` colours). Delivered by
  `GRA-RUST-1` to `GRA-RUST-4`; the plan is
  `../docs/superpowers/plans/2026-12-18-grafita-rust-plan.md`.
- The package, binary and app id are `grafita` and `org.celestina.Grafita`,
  served through `celestina_core::activation`: a second launch or Siderita's
  «Abrir en» opens a tab in the running window and a bare one raises it; files
  dropped on the window open as tabs, decoded by `celestina_core::file_uri`.
- `grafita-core` owns content-based text acceptance, byte/newline-preserving
  editing, undo/redo, search/replace, conflict detection, loss-free save and
  generation/revision-aware outcomes; Siderita's embedded editor consumes it
  too. Documents imported from `.docx`, `.odt`, `.epub`, `.rtf`, PDF or gzip
  follow [document import](docs/contracts/document-import.md).
- Encodings: bytes that are not UTF-8 are guessed with `chardetng` (supplied by
  the application) and kept only if re-encoding reproduces the file exactly;
  there is no encoding picker.
- The window follows the suite's appearance file (reduced motion, text
  scale); its own remembered text size and wrap mode live in
  `$XDG_CONFIG_HOME/grafita/preferences`.
- The version is the one in `Cargo.toml`; [the version history](../docs/version-history.tsv)
  records each delivered one.
- Rollback to the Qt build: the last Qt release artifact, recorded in
  [the `GRA-RUST-2` evidence](../docs/evidence/2026-12-18-gra-rust-2.md).

## Conditional work, not active debt

- Extract a shared visual editor surface only after the author accepts that
  design-system API and all consumers can be validated together.
- Revisit large-document architecture only with a measured startup, memory or
  latency failure.

IME, AT-SPI, reduced-motion and cross-user/xattr reproduction are outside the
current plan; they receive a validation item only when the author asks.

## Records

- [Implementation roadmap](ROADMAP.md)
- [Author validation](VALIDATION.md)
- [Content activation contract](../docs/contracts/content-activation.md)
- [Registry entry](../docs/projects.toml)
- Earlier Qt-era detail (G0–G13, `GRA-H1`, `CONV-1`, `FEEDBACK-*`): the
  [archived roadmap](docs/history/roadmap-through-2026-08-03.md), `docs/evidence/`
  and the Git history.
