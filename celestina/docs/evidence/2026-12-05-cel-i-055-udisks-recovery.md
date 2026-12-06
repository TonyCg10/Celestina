# Evidence: CEL-I-055 — nothing is mounted while udisks comes back

- **Date:** 2026-12-05
- **Scope:** `CEL-I-055`, celestina, `celestina/src/storage/worker.rs`
- **Environment:** worktree `celestina-CEL-I-055` on `46ada8d6`; tests on the private fake bus only
- **Artifact:** not applicable: the landing builds and verifies the shell

`CEL-I-044`'s evidence named the gap in its limits: after a restart of `udisksd`, a partial first answer could drop present blocks from the start set, and a stick present since the start, not mounted, would then mount. The author asked on 2026-12-05 to fix it as a security issue.

What changed:

- Every read goes through `State::read`, the eject's reads included. A read that answers after udisks was unavailable, or after the pump saw `NameOwnerChanged` for `org.freedesktop.UDisks2`, opens a recovery window of `RECOVERY` (10 s; `Timing::recovery`) before its answer is absorbed.
- During the window no block is forgotten, every block that shows up joins the baseline and `seen`, and nothing is mounted or announced. The devices are still listed. The tree is read again when the window ends and the usual rules resume.
- The baseline is rebuilt on every read from the start set's listed blocks, so a block that comes back right after the window is still part of it.
- The worker's writes are unchanged: `Mount`, `Unmount`, `PowerOff`, `Eject`.

Accepted by the author's approval of the design: a stick plugged in within the window is listed but not mounted by the shell.

## Procedure

Tests first; the first two failed before the change. Final review `CEL-I-055.R` by a different model, three rounds (sensitive path): round 1 found an eject's read absorbing before the window opened and a race between the pump's two flags (fixed in `07422de9`); round 2 found the restart flag lost when the read that took it failed, and a change during a read seen one read late (fixed after it: the flag is taken before and after the read and kept for the next read when the read fails); round 3 found that flag lost when the failed read dropped the link with its pump, on an eject's read that does not mark udisks unavailable (fixed after it: the state keeps `restart_pending` until a read answers).

```
RUST_TEST_THREADS=3 cargo test --lib storage::
cargo clippy --all-targets --locked -- -D warnings
cargo fmt --all -- --check
```

## Result

- **Exit:** 90 storage tests passed, 0 failed; clippy and fmt clean
- New tests: `a_partial_answer_after_udisks_returns_mounts_nothing`, `a_restart_between_two_reads_mounts_nothing`, `a_read_outside_the_refresh_after_udisks_returns_mounts_nothing`, `a_restart_seen_before_a_failed_read_opens_the_window_at_the_next_answer`, `a_stick_plugged_after_the_window_is_mounted`, `a_block_absent_at_the_end_of_the_window_is_forgotten`

## Limits

- No test makes a real read fail; `a_restart_seen_before_a_failed_read_opens_the_window_at_the_next_answer` sets the pending restart and drops the link by hand.
- No real `udisksd` was restarted; the owner change is set on the pump's flag by hand, and the pump's recognition of the signal rests on `bus_signal`'s own tests.
- A `NameOwnerChanged` that arrives while the pump itself is being replaced is not seen; the window then opens only if a read failed.
- The windows' tests depend on a 1 s window and a 1 s sleep; a very loaded machine could make them flaky.

## Landing

- **Base revision:** `46ada8d6f226efef453d84bcc01b16f6601733c2`
- **Tier:** medium (bug, 300 lines, zone celestina/src/storage)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, smoke phases cutover only, manifest source_fingerprint sha256:97c95ebe1f6e2b7e09e3c951e6275ee43dfe0ffdbc4a0f68b8a3b1fcab3751f4, verification_fingerprint sha256:7deed5414b5120b8a09283803e933fe552d58a18d6f83e890884f64b2590522b
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
