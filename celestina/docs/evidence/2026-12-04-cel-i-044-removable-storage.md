# Evidence: CEL-I-044 — removable storage

- **Date:** 2026-12-04
- **Scope:** large unit; `CEL-I-044`: `celestina-rs/crates/celestina-shell/src/storage.rs`, `celestina-rs/crates/celestina-shell/src/settings.rs`, `celestina/crates/celestina-fake-system/`, `celestina/src/storage/`, `celestina/src/pieces/storage.rs`, `celestina/src/island/`, `celestina/src/sheet/`, `celestina/src/app.rs`, `celestina/src/copy.rs`, `celestina/crates/celestina-paint/src/theme.rs`, the scripts' duties objects and the cutover smoke
- **Environment:** worktree `celestina-CEL-I-044`, built on `CEL-I-042` and `STYLE-ICONS-7` before they landed, then rebuilt by cherry-pick on `main` at `e4e691ec` and at `f84b928c`; toolchain pinned by `celestina/rust-toolchain.toml`
- **Artifact:** not applicable in the session: the landing builds and verifies
- **Preview:** the third wave preview, variant A, approved by the author on 2026-12-04; plan `docs/superpowers/plans/2026-12-04-celestina-removable-storage-plan.md`

A worker on the system bus follows UDisks2 and reads each mounted drive's free space, after each change and every 30 seconds while something is mounted. The worker's reads may start `udisksd` by bus activation while udisks is not known present (the author's choice of 2026-12-04); every write, and every read while udisks answers, carries `NoAutoStart`. It mounts a USB stick or external disk plugged in after the shell started, never one present at its first answer and never a block with an `fstab` or `crypttab` entry. While the shell's own lock holds the session, it mounts and announces nothing; at the unlock it mounts, by the same rules, what came meanwhile and is still there (the author's choice of 2026-12-04). Each such drive gets one notice, updated in place: `"Abrir"` and `"Expulsar"` while mounted, a spinner while ejecting, `"Ya puedes quitarlo"` once it may be pulled out, `"Reintentar"` when files are open on it. An unknown format, an encrypted volume (never unlocked) and a failed mount get notices of their own with no action. Ejecting unmounts every volume, then powers the drive off (or ejects an optical one), and stops at the first failure. `"Abrir"` opens udisks' own mount point; a label never reaches a path or an argument. The `storage` bar piece shows the mounted drives, with a sheet that lists each one with its free space and an eject button, plus a row that opens the media folder. `duties.storage` turns all of it off.

## Procedure

```sh
cd celestina && cargo test --locked -p celestina
cd celestina-rs && cargo fmt --all -- --check
cd celestina-rs && cargo clippy --workspace --all-targets --locked -- -D warnings
cd celestina-rs && cargo test --workspace --locked
python3 scripts/session-checks.py celestina
bash scripts/check-architecture-contract.sh
```

Every test ran with `RUST_TEST_THREADS=3`, and each build waited until at most one other worktree was compiling.

## Result

- **Exit:** on `7267282b`: `celestina-rs` fmt 0, clippy 0, workspace tests 0; `session-checks.py celestina` 0. On `c6670e5e`: `cargo test -p celestina` 0 (3386 library tests passed, 1 ignored), `celestina-shell` tests 0, clippy and fmt 0. On `6cabe9e7`: `celestina-shell` tests 0; `session-checks.py celestina` 0 (fmt, clippy `-D warnings`, workspace tests; stamp written); `check-architecture-contract.sh` 0. On `1f172894`: `session-checks.py celestina` 0 (stamp written); `check-architecture-contract.sh` 0. Rebuilt on `main` at `e4e691ec`, on `d64872bc`: `session-checks.py celestina` 0 (stamp written), `celestina-shell` tests 0, `check-architecture-contract.sh` 0. Rebuilt again on `main` at `f84b928c` (after `CEL-I-043`), on `91e27a87`: the same three 0.
- **Diff outside documents:** 8432 lines added and 27 removed (from `89eabca3` to `1f172894`), in 42 files.
- **Review:** two rounds (Fable, `/code-review` high), reading only. Round one: no blocking finding, eight important and five minor. Fixed in `c6670e5e`: a block probed during an eject could be mounted before the power-off; the usage was read with `statvfs` on the loop's thread and never refreshed; a failed eject's notice vanished when the drive left; an unrecognized drive's notice outlived the drive; a reader or tray empty at start never mounted its media; a failed read skipped its backoff; a nameless drive was called `Disk`; a sheet's eject did not redraw the other outputs; a hostile mount path reached the notice text. Round two: no blocking finding. Fixed in `6cabe9e7` without another reviewer: a card pulled from a reader left its notice; a busy notice stayed after its drive left; a plug still settling could overwrite the eject's notice; the usage read sat inside the eject, between its unmounts and its power-off.
- **The author's choices, read by the session without another reviewer:** the hold under a locked session (`99e51074`) and the activation by the worker's reads (`eb06ddb5`). While applying them the session found that zbus 5.19 applies a connection's `method_timeout` to `call_method` only: every udisks call of the worker, made with flags, had no bound. `1f172894` races each call against its bound. Its test (an `Unmount` that never answers ends the eject as a failure within the write bound, with no power-off) hung past 300 seconds without the race.

## Limits

- The session never touched the real udisks: no mount, polkit prompt or power-off of a real device. The fake system's UDisks2 copies the properties recorded from the author's two USB disks and a stick fixture.
- The session ran nothing on screen: no shell, nest or capture. It judged the piece, the sheet and the notices from unit tests and the approved preview.
- The cutover smoke now starts the storage duty over the dead system bus and expects `storage duty off` at the switch; the session did not run it (the landing's smoke does).
- The session did not exercise the polkit prompt for unmounting another user's mount.
- A card pulled from a reader (the drive stays, the block loses its media) has no worker test: the fake cannot change the size of a block it already exports. Neither does a block added to a drive during its eject.
- The session checked the sheet's redraw of the other outputs (`Message::ShelfRedraw`) by reading only: `App` has no test harness.
- The kind rule, approved by the author on 2026-12-04: a USB drive of 300 GB or less is titled `"USB"`, a larger one `"Disco externo"`.
- The session tested the hold and the activation on the fake's private bus only: no real lock, and no real activation of `udisksd`. No test carries the lock child's `locked` and `unlocked` lines through `App` to the hold (`App` has no test harness); a session locked by another locker does not hold mounts, and a shell restarted under a locked session starts unheld.

## Follow-up

- `celestina/src/connectivity/power.rs` calls with `call_with_flags` too, so its `CALL_TIMEOUT` bounds nothing (older than this unit; zbus 5.19 applies `method_timeout` in `call_method` only).

For the author to decide:

- After a restart of `udisksd`, a partial first answer could drop present blocks from the start set, and a stick present since the start, not mounted, would then mount.
- A block whose size reads 0 for a moment, then its full size, counts as new media: a disk present at start would mount, and a volume unmounted by hand could mount again. Whether udisks ever reports such a size is unknown.
- When the person closes the `"Expulsando…"` notice and the eject then fails because the drive left, the failure notice names the drive with the fallback word.

## Landing

- **Base revision:** `f84b928c3be634b33e4f07b42ef647030eecd65c`
- **Tier:** critical (sensitive path celestina/scripts/lock-rehearsal.sh)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:cad2dce0a5138fcc025c56af8878597f68348c9d672a6cf233b07a79167945bd, verification_fingerprint sha256:78754ecef2d1982bb2617782f2c2269c28c30b82c238fdd5ea7425b18eab5b0b; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:cd488efdd010f4149397a7a801318752ede656cad3a8c86ae3198e6c2db50773, verification_fingerprint sha256:eb3f2f747f64555072a5174e636de83c702ddabadcc60d88994a74bcf3227a80
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
