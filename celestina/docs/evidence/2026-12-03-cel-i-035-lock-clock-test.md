# Evidence: CEL-I-035 — the lock's clock test at a minute boundary

- **Date:** 2026-12-03
- **Scope:** `CEL-I-035`, maintenance: one test of `celestina/crates/celestina-lock/src/clock.rs`, `clock::tests::resume_from_suspend_redraws`. Test code only, under `#[cfg(test)]`; no shipped line changes. The path is sensitive (the session lock), so the unit is ordinary, not light
- **Environment:** worktree `celestina-CEL-I-035`, branch `unit/celestina/CEL-I-035` on `c9863f30`; toolchain 1.97.1; the session's dev profile
- **Artifact:** not applicable in the session: the landing builds and verifies

## Cause

The `celestina` workflow failed on `58e60316` at `clock.rs:429`, `and is quiet until then`; its second attempt passed. The test re-arms the real `timerfd` for the next minute boundary of the wall clock and then asserted that it stays quiet for 20 ms. A run whose 20 ms straddle that boundary sees the timer fire, as it should, and failed. The check just above it had the same dependence, in a far narrower window: a timer that has already fired reads back an all-zero `it_value`.

Both checks now accept "the boundary has passed" in place of "still armed" and of "quiet", read from the same realtime clock the timer uses. The boundary comes from `next_minute_boundary`, which `service` also arms with, so the test first asserts by itself that it lies within the following minute; with that, a timer that fires before its boundary still fails the test.

## Procedure

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --locked -p celestina-lock
python3 -I boundary-repro.py TEST_BINARY clock::tests::resume_from_suspend_redraws OFFSET_MS...
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
```

`boundary-repro.py` is a throwaway script of the session: it starts the test binary `OFFSET_MS` before the next minute boundary, once per offset.

## Result

- **Exit:** `fmt` 0; `clippy` 0; `cargo test -p celestina-lock` 0 on its last run (144 passed and 1 ignored in the library; every integration target passed); the three guards 0
- **The failure, reproduced:** the test binary built from `c9863f30`, started 14, 10, 18 and 6 ms before a minute boundary: 4 of 4 runs failed at `clock.rs:429`, `and is quiet until then`
- **The fix:** the binary built from this branch, started 14, 10 and 6 ms before a boundary: 3 of 3 passed. An earlier state of the fix, without the independent check of the boundary, passed 4 of 4 (14, 14, 10, 18 ms)
- **Review:** 1 round (Opus; the session ran on Fable 5.2), reading only: no critical finding, 1 important and 3 minor. Fixed: the boundary's own check (important) and the comment. Deferred: see Follow-up. The four lines of that fix were not read again by a reviewer

## Limits

- The fix was not run on GitHub's runners; the landing's push starts that workflow.
- Only this test was changed. Other tests that depend on timing under load were not looked at.

## Follow-up

- A step of the realtime clock (NTP in step mode) during the test's short waits makes the descriptor readable through `CANCEL_ON_SET` and fails lines of this file's two tests that use the real descriptor. Older than this unit and very unlikely on a runner; not changed.
- `celestina-lock/tests/signals.rs`, `a_sigterm_right_after_the_spawn_does_not_kill_the_lock`, failed once in this session with a load average of 15 from another session's verification, and passed when repeated. Not touched.
- `cargo clippy -p celestina-lock --all-targets -- -D warnings` alone reports `key_repeat_input` of `celestina-wayland` as dead code; the documented `--workspace` invocation is clean. Not touched.

## Landing

- **Base revision:** `c9863f301d7da90814a0c53840683446064e8afe`
- **Tier:** critical (sensitive path celestina/crates/celestina-lock/src/clock.rs)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:e7e83d70dc350fb33709290c7cb51cc59b5c3126da8e4d3bdbc2acfbbdaa0a69, verification_fingerprint sha256:41c064a2a8a3234909becc0b726754dc5408dcf62b430f17fc59266402282c3a
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
