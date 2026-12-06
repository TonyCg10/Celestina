# Evidence: CEL-I-053 — Flatpak updates and the filtered updates step

- **Date:** 2026-12-05
- **Scope:** small unit; `CEL-I-053`, built on `CEL-I-043`
- **Environment:** worktree `celestina-CEL-I-053`, on `041f8f8c`; toolchain pinned by `celestina/rust-toolchain.toml`; host Flatpak 1.18.6
- **Artifact:** not applicable in the session: the landing builds and verifies
- **Preview:** variant B approved by the author on 2026-12-05, `previews/2026-12-05-cel-i-053-actualizaciones/index.html` outside the repository (built by its `build.py` from `celestina-style`'s font and icons)
- **Plan:** `previews/2026-12-05-cel-i-053-actualizaciones/plan.md` outside the repository

After `checkupdates` and `paru -Qua`, the worker in `celestina/src/providers/updates.rs` runs `flatpak remote-ls --updates --columns=application,arch,branch,version,name` and, only when that listed something, `flatpak list --columns=application,arch,branch,version`, with the same `nice -n 19`, `LC_ALL=C`, bound, output caps and group kill as the other two. It runs them as the user and never runs `flatpak update`. A missing `flatpak` drops the Flatpak count, as a missing `paru` drops the AUR's; a failed `remote-ls` keeps the last Flatpak packages beside the fresh system list and marks nothing failed, so one Flatpak remote that is down never freezes the system count; a failed `flatpak list` only leaves the old versions empty. The parser in `celestina-rs/crates/celestina-shell/src/updates.rs` drops `*.Locale` and `*.Debug` ids, joins the installed versions on application, arch and branch, names a row by the name column or else its id, and gives the branch when a ref has no version. The worker publishes `Checking` around each check.

The step lists `"Todas"` and a chip for each origin with updates when two or more have them; one origin only shows its count, as before. Under `"Todas"` a row keeps its origin caption; under one origin the caption goes. The session core cuts the shown rows' names with `fit_end` and their versions with `fit_middle`, with the measure the sheet body already passed it, and keeps the cuts until the snapshot or the theme changes. A 24 px button beside the age asks for a check; while one runs it is off and a `loader-circle` turns beside `"Comprobando…"` (it holds still under reduced motion). The footer shows `"Actualizar sistema"` (`kitty -e paru`, or `kitty -e sudo pacman -Syu` without `paru`) and `"Actualizar Flatpak"` (`kitty -e flatpak update`) for the groups with updates, the larger group in the accent and rightmost. A Flatpak whose version did not change says `"67.7 · revisión nueva"`. The loader's stepped angle moved into `launcher::lookup::turned`, which the launcher, the storage piece and the step now share.

## Samples

- `flatpak remote-ls --updates --columns=name,application,version,branch,ref,download-size`, recorded on the host: one row, `Botellas`, `com.usebottles.bottles`, `67.7`, `stable`, about 1.8 s; tab separated, no header when piped. `flatpak list` gave `67.7` for the same ref: a new commit with the same version.
- `--user` and `--system` each, recorded: the system installation held that row, the user installation none.
- An agent wrote the fixtures `flatpak-remote-ls.txt` and `flatpak-list.txt` by hand in that format and column order; the session recorded no output with several updates, a failure or no network.

## Procedure

```sh
RUST_TEST_THREADS=3 python3 scripts/session-checks.py celestina
```

## Result

- **Exit:** `session-checks.py celestina` 0 with `RUST_TEST_THREADS=3` (fmt, clippy `-D warnings`, workspace tests; stamp written, 152 s); the chunks' own runs: `celestina-shell` updates 31 passed, `celestina` workspace 4776 passed before the review fixes
- **Review:** one round (Opus, `/code-review` high; Sonnet implemented both chunks). Fixed: a failed `flatpak remote-ls` froze the system list and showed the offline panel; the cut cache could clear in the middle of a window's pass; `"Reintentar"` asked for a check while one ran (now faint and inert, with a test). Wrong: the busy flag's repaint (the sheet's `bump` draws it, as for a new snapshot). Left: kitty closes when the update ends (`paru` did already); each check redraws every Island twice
- **Simplify:** the loader's stepped angle shared by the launcher, the storage piece and the step (`launcher::lookup::turned`); the filter counts read one split; an unused `Filter::of` removed

## Limits

- Nobody looked at the screen: no shell run, no nest, no capture. Structure tests cover the chips, the filter, the cuts with a fixed-advance measure, the check-again button, the spinner and the footer; the author checks them in `VAL-CEL-I-053`.
- Island tests set the checking flag by hand to cover the path to the open step; no test drives `App` from the worker's `Checking`.
- No test runs `flatpak` or `kitty`; tests check the argument vectors and the fake runner's order.
- The worker watches only `/var/lib/pacman/local`: it sees a Flatpak you install or update by hand at the next scheduled check, or when you press the check-again button.
- The check-again button has no accessible name: no sheet body in the shell has one today (`"Volver"` neither).

## Landing

- **Base revision:** `0de054b73c8b6d530641aea3528e735cf1d78e71`
- **Tier:** large (milestone, 9 zones: celestina-rs/crates/celestina-shell, celestina/src/app, celestina/src/copy, celestina/src/island, celestina/src/launcher, celestina/src/providers, celestina/src/session_menu, celestina/src/sheet, celestina/src/storage)
- **Check:** `production_artifact.py check celestina --require-verified` exit 0: artifact: celestina current; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: artifact is not verified yet; run verify-production.sh
- **Build:** celestina-rs verify: verify-production.sh exit 0, manifest source_fingerprint sha256:cf963d07c26e9fd866192b2640019006d00ae3f2da021170e1013f7c236a194b, verification_fingerprint sha256:230924defe737b2851fbc0ddbd81fa023befd4bf22be14d168a5f8d7bd979214
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
