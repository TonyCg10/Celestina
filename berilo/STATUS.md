# Berilo status

- **Updated:** 2026-12-26
- **Implementation:** `BER-1` (plan chunks 1–22) on branch `unit/suite/BER-1`;
  evidence [2026-12-20-ber-1.md](../docs/evidence/2026-12-20-ber-1.md).
- **Author validation:** none yet; nobody has run Berilo. Rows `VAL-BER-1-*` in
  [VALIDATION.md](VALIDATION.md).
- **Known gaps:** the evidence's Limits: file upload and HTTP auth, DevTools,
  `mlock`, vault search and save, package storage and link install, split view
  control, fullscreen notice.

## Current checkout truth

- Packages `berilo` (library and binary), `berilo-engine` (system CEF,
  off-screen), `berilo-pinentry` and the pure crate `berilo-core`.
- Profiles (BER-5): the picker lists every saved profile, switches the window to one, opens one
  in a second window of the same process, and creates, edits and deletes them. Packages
  `berilo-tabs`, `berilo-profiles`, `berilo-page`, `berilo-vault-io` and `berilo-guard` hold the tab lifecycle,
  the profile registry, the shield and clipboard helpers, and the vault calls (crate size cap).
- Command line: `[URL...]`, `--perfil ID` (`[a-z0-9-]`, up to 32),
  `--ventana-nueva`, `--exit-after`, `--metrics`.
- The vault needs the suite's `rbw` under `/usr/lib/berilo/` and
  `berilo-pinentry` under `/usr/bin/`.
- A blank tab shows Berilo's home page (search and most visited sites);
  the home button and Alt+Home take the active tab there (BER-6). Ajustes can
  turn its sites off per profile; notices sit at the lower right and close on
  a press (BER-7).
- Every choice lives in `ajustes.toml` (BER-11): `berilo-settings` holds the
  registry and the file, `berilo-settings-ui` draws the page from it, and each
  consumer reads its values there. The eight cases no setting reaches are in
  section 11 of the threat model.
- `python3 scripts/session-checks.py berilo` runs the CEF and vault security
  harnesses (`berilo/scripts/security-harness.sh`).
