# Evidence: the shell exports the greeter's backdrop (CEL-I-021)

- **Date:** 2026-12-02
- **Scope:** ordinary unit; `CEL-I-021`
- **Environment:** worktree `celestina-CEL-I-021`
- **Artifact:** not built here; the landing builds and verifies the shell
- **Review:** 2 rounds (Opus 5.5; the second read only the fixes). Fixed: the export failing
  without a setgid directory, nested shells writing the real file, a failed write never tried
  again (all important in round 1); round 2 found none. Deferred nits: under Follow-up

## Procedure

New module `celestina/src/wallpaper/greeter_backdrop.rs`. It builds the bundle
with `lock::bundle::with_thumbnails(0, None, store)` and the lock-proto
encoder, and writes it to `/var/lib/celestina-greeter/backdrop/backdrop.clkb`
without `atomic_file::replace` (which creates directories and follows links):
it opens the parent and the directory with `O_NOFOLLOW | O_DIRECTORY`, checks
the directory's owner (the shell's effective user) and that group and others
cannot write, writes a temporary file with `O_EXCL | O_NOFOLLOW` at mode 0640,
sets the directory's group, syncs, renames in the directory and syncs it. A
worker thread owned by `Exporter` does the encoding and the file: bursts
coalesce, identical bytes are skipped, at most one write per second, each
failure reason logs once (`info` when the directory is missing, `warn`
otherwise).

Call site: `celestina/src/wallpaper/surface.rs` (`Wallpapers` kicks the
exporter after each hook that can change the thumbnails; one atomic compare
when nothing changed) and `celestina/src/wallpaper/thumbnail.rs` (a version
counter on `ThumbnailStore`). `celestina/src/app.rs` is not touched: `new`
starts the exporter (not in tests).

Run from `celestina/`:

- `cargo test --locked -p celestina --lib greeter_backdrop`: 18 passed after the fixes (red first: the tests did not compile
  against the old signatures).
- `cargo test --locked -p celestina --lib wallpaper`: 93 passed (the filter also ran `lock_scripts` 25, `greeter_scripts` 12, `nest_run` 28 in a separate run).
- `cargo fmt --all -- --check`: exit 0.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: exit 0.
- `cargo +1.100.0 clippy ...`: exit 101 on one error in
  `src/launcher/lookup.rs:65` (`double_must_use`), a file this unit does not
  touch; nothing from the new code.

## Review round 1 fixes

- I1: the author is not in group `greeter`, so `fchown` would fail. The
  directory must now be setgid (install step 5 uses mode 2750; an existing
  install runs `sudo chmod 2750 ...`); `export_to` refuses a directory of
  another group than the shell's that is not setgid, and refuses a new file
  whose group is not the directory's. Tests
  `a_directory_of_another_group_without_setgid_is_refused`,
  `a_setgid_directory_of_another_group_is_accepted`.
- I2: `CELESTINA_GREETER_BACKDROP=0|false` (read once, the brightness
  switches' rule) turns the export off; `scripts/dev-session.sh` pins it to 0
  unless the caller set it, with the same notice. `smoke.sh`, the smoke phases
  and the rehearsals start their shells through `dev-session.sh`, so they are
  covered; no other script starts a shell on its own. Tests
  `the_variable_turns_the_export_off_by_the_shared_rule`,
  `dev_session_pins_the_greeter_backdrop_export_off`.
- I3: the worker remembers bytes only after a successful write, so the next
  change retries without a timer. Test
  `a_failed_write_is_tried_again_on_the_next_change`.

## Result

- **Exit:** the unit's tests pass; the 1.100.0 clippy error is outside it.

## Limits

- No real greeter run and no run of the shell: the greeter's reading side was
  tested in CEL-I-020; `VAL-CEL-I-021` covers the live path.
- A directory of another group is tested only by injecting the effective
  group; the real `greeter` group on a real setgid directory is for
  `VAL-CEL-I-021`.
- The "unwritable directory" test returns early when run as root.
- The 1.100.0 clippy error is the lint `clippy::double_must_use` at
  `celestina/src/launcher/lookup.rs:65`, a file this unit does not touch; CI
  pins 1.97.1, where the workspace is clean.
- A bundle with no output block is never exported (the previous file stays),
  so a shell that never decodes leaves the old picture in place.
- A write may be dropped when the shell exits during the one-second wait.

## Follow-up

- Review nits left: with the wallpaper duty off or every output on its fallback, the greeter keeps
  the last exported picture; at start the first decoded output alone replaces the previous complete
  file until the others decode; dropping the exporter joins its worker on the loop thread without a
  bound; temporary files of a killed shell are not swept; a failing write does not keep the 1 s
  spacing (each attempt still needs a change); the switch logs at `info` where the backlight's logs
  at `warn`, and the behavioural nest test does not cover it; the design (§5.4, §8) still says
  `atomic_file::replace` and mode 0750 for `backdrop/`.

## Landing

- **Base revision:** `6b2cafe345cbe817a68ac29fee46a726ad385407`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:a61cc73c838f129f22b3006e6bd3e19c00abdf22439240c37359d0aa774a84ee, verification_fingerprint sha256:fc1f49c752eaff509222e6afae2de9f083fa164408badc1370da8680c31ed266
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
