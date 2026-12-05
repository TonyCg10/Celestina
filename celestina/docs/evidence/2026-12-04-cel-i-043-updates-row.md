# Evidence: CEL-I-043 — pending updates in the session menu

- **Date:** 2026-12-04
- **Scope:** small unit; `CEL-I-043`, built on `CEL-I-042`
- **Environment:** worktree `celestina-CEL-I-043`, on `e4e691ec`, after `CEL-I-042` landed; toolchain pinned by `celestina/rust-toolchain.toml`; host `checkupdates` 1.13.1, `paru` v2.2.1
- **Artifact:** not applicable in the session: the landing builds and verifies

A worker in `celestina/src/providers/updates.rs` runs `checkupdates`, then `paru -Qua`, each under `nice -n 19` with `LC_ALL=C`, bounded to 120 s, its output capped at 4 MiB and its stderr at 64 KiB. A run cut short gets `TERM` on its process group, then `KILL` 1.5 s later. It checks two minutes after the start, every six hours, 30 s after a resume, 15 minutes after a failed check, when `/var/lib/pacman/local` changes, when the list opens (at once after a failure) and on `"Reintentar"`. It never runs `sudo`, `pacman -Sy` or `paru` with any flag but `-Qua`. The parser in `celestina-rs/crates/celestina-shell/src/updates.rs` drops AUR VCS packages (`-git`, `-svn`, `-hg`, `-bzr`, `-cvs`, `-darcs` and any `latest-commit` target), keeps every repository package and keeps epochs. `CELESTINA_UPDATES=0` or `false` starts no worker, by the shared switch rule; `dev-session.sh` pins it to `0` in every nest and smoke, with the author's word of 2026-12-04 in this session.

The session piece shows a 7 px dot while updates wait. The menu's first row shows the count and opens a 420 px step with the list capped at 392 px, the origin of each package (`"Oficial"` or `"AUR"` in the warning role), an error panel with `"Reintentar"`, arrow and page keys that scroll the list, and the button `"Actualizar en terminal"`, which runs `kitty -e paru`, or `kitty -e sudo pacman -Syu` once the worker found no `paru`, and closes the sheet. The shell never runs `sudo` itself.

## Samples

- `checkupdates` with nothing pending, recorded on the host: stdout empty, exit `2`, 0.7 s.
- `paru -Qua`, recorded on the host, exit `0`: the fixture `paru-qua.txt` keeps it verbatim. Four of its five lines are VCS packages; the parser keeps one, `decent-sampler-bin`.
- No update was pending, so the session could not record `checkupdates` with updates: an agent wrote `checkupdates-some.txt` by hand in the tool's format, with an epoch.
- The session did not record the exit of `paru -Qua` with nothing pending; the worker reads exit 1 with no output as nothing pending, unless stderr has a line that starts with `error`.

## Procedure

```sh
python3 scripts/session-checks.py celestina
```

## Result

- **Exit:** `session-checks.py celestina` 0 after the rebase on `e4e691ec`, with `RUST_TEST_THREADS=3` (fmt, clippy `-D warnings`, workspace tests; stamp written); documentation and language contracts 0
- **Review:** two rounds (Fable, `/code-review` high; the second read by hand after the skill hit a usage limit). Round one: nine findings fixed (a changed list that did not redraw, a resume check before the network and no retry for six hours, a paru failure said only on stderr, a kill with no `TERM`, no keyboard scroll, ages in minutes only and frozen, a long version hiding the origin, a shared test clock, the row focusable under a confirmation). Round two: two fixed without another reviewer (a paru warning failing every check, a focus ring after the step empties); three deferred below

## Limits

- Nobody looked at the screen: no shell run, no nest, no capture. Structure tests cover the dot, the row, the 420 px step and the tints; the author checks them in `VAL-CEL-I-043`.
- No test starts `kitty` or `paru`; a test checks the argument vector.
- The worker wakes every 200 ms, the pattern of `connectivity/power.rs`, so a shutdown is seen at once.
- A long name or version is cut at the row's edge without an ellipsis: the view has no text measure.

## Follow-up

- The author's decisions of 2026-12-04 changed the unit after its review, and the session read them alone: the VCS rule on AUR packages only, the `CELESTINA_UPDATES` switch and its pin in `dev-session.sh`, and `sudo pacman -Syu` when `paru` is missing.
- A list opening queued during a failed check runs one more check at once; a cut run whose child was already reaped gets `TERM` and `KILL` with no grace between; `a_cut_run_gets_sigterm_first` keeps under a second of margin on a loaded machine.

## Landing

- **Base revision:** `e4e691ecc4f645c98947c1dc9d1a6d19a20a7d63`
- **Tier:** critical (sensitive path celestina/scripts/dev-session.sh)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:52504852490273304d5392993684e24e0d64ae781289405212500c8a4b7fcdc2, verification_fingerprint sha256:d507ffbd1b377bdad95fc1e79757efbe627696dfb9a8e24c8cc4d3b637d7d4d9; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:d609125939c1f975c5a188ee445d2b78c2229dbc614e59682b83b37c46873b2c, verification_fingerprint sha256:eb3f2f747f64555072a5174e636de83c702ddabadcc60d88994a74bcf3227a80
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
